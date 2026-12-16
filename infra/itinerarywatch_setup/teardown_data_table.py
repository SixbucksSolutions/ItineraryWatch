"""The teardown's `data-table` step: the retained data table, only when empty or asked for.

RFC 2119 keywords; the capitals are load-bearing. docs/setup-by-hand.md 9.3 as calls, E0.10-T03-S02,
within the epic's "`teardown`" and D190:

- **`itinerarywatch-data` is retained by the application stack, with deletion protection on**
  (`app_stack.py`), so the stack's delete leaves it, and this step deletes it.
- **An empty table is deleted**: its deletion protection turned off, then the table deleted and
  waited on until it is gone.
- **A table that holds an item is deleted only with `--delete-data`** (`Context.delete_data`),
  which is the one way the history goes. **Without it the table is left exactly as it is, its
  deletion protection included**: nothing is changed, the steps after it still run, and the
  teardown then ends with exit 3, naming the table and the flag (D190).
- **It runs after the account guard** (D168), and **is idempotent**: a table already gone is
  success, and one being deleted is waited on. It needs no stage's record, only the recorded
  account, so a run again with `--delete-data` finds it after a run that left it.

DynamoDB's API reference, for each call: DescribeTable
(https://docs.aws.amazon.com/amazondynamodb/latest/APIReference/API_DescribeTable.html), Scan
(https://docs.aws.amazon.com/amazondynamodb/latest/APIReference/API_Scan.html), UpdateTable
(https://docs.aws.amazon.com/amazondynamodb/latest/APIReference/API_UpdateTable.html) and
DeleteTable (https://docs.aws.amazon.com/amazondynamodb/latest/APIReference/API_DeleteTable.html).
"""

from dataclasses import dataclass
from typing import TYPE_CHECKING

from botocore.exceptions import ClientError

from itinerarywatch_infra.config import DATA_TABLE_NAME
from itinerarywatch_setup import suggest
from itinerarywatch_setup.errors import CheckRefused, ProviderRefused
from itinerarywatch_setup.stage_aws import AWS
from itinerarywatch_setup.undo import aws_code, aws_refusals, guard, guard_report, report, wait_for

if TYPE_CHECKING:
    from mypy_boto3_dynamodb import DynamoDBClient
    from mypy_boto3_dynamodb.type_defs import TableDescriptionTypeDef

    from itinerarywatch_setup.stages import Context, StageReport

STEP_NAME = "data-table"
DATA_TABLE_STEP = "teardown-data-table"
DELETE_DATA_FLAG = suggest.DELETE_DATA_FLAG
DELETING = "DELETING"
TABLE_INTERVAL = 5.0
TABLE_LIMIT = 600.0
# Pages a scan for one item reads at most, so that no answer holds a run for ever. A scan MAY
# answer an empty page with a `LastEvaluatedKey` (the Scan page), so more than one is read.
_SCAN_PAGES_MAX = 1000
_NOT_FOUND = "ResourceNotFoundException"


def _table(dynamodb: DynamoDBClient) -> TableDescriptionTypeDef | None:
    """Return the data table's description, or `None` when there is no such table.

    Raises:
        ClientError: AWS refused, other than to say the table does not exist.
    """
    try:
        return dynamodb.describe_table(TableName=DATA_TABLE_NAME)["Table"]
    except ClientError as error:
        if aws_code(error) == _NOT_FOUND:
            return None
        raise


def holds_items(dynamodb: DynamoDBClient) -> bool:
    """Say whether the data table holds at least one item, by a scan of one item at a time.

    `ItemCount` is not read: DescribeTable's page says DynamoDB updates it about every six hours.

    Raises:
        ClientError: AWS refused.
        ProviderRefused: The scan did not end within its page limit.
    """
    start: dict[str, object] | None = None
    for _ in range(_SCAN_PAGES_MAX):
        page = (
            dynamodb.scan(
                TableName=DATA_TABLE_NAME,
                Limit=1,
                Select="COUNT",
                ExclusiveStartKey=start,  # type: ignore[arg-type]  # The key it was given back.
            )
            if start is not None
            else dynamodb.scan(TableName=DATA_TABLE_NAME, Limit=1, Select="COUNT")
        )
        if page.get("Count", 0) > 0:
            return True
        last = page.get("LastEvaluatedKey")
        if not last:
            return False
        start = dict(last)
    words = f"Its scan of {DATA_TABLE_NAME} did not end within {_SCAN_PAGES_MAX} pages."
    raise ProviderRefused(AWS, DATA_TABLE_STEP, words)


def kept_message(domain: str) -> str:
    """Return the refusal a teardown ends with when the table holds items and no flag was given."""
    teardown = suggest.command("teardown", domain=domain, flags=(DELETE_DATA_FLAG,))
    return (
        f"The table {DATA_TABLE_NAME} holds the instance's history, so it was left as it is, its"
        f" deletion protection on. Run `{teardown}` to delete it and the history with it; that"
        " cannot be undone."
    )


@dataclass
class DataTableStep:
    """`data-table`: delete the retained data table, empty or with `--delete-data` (D190)."""

    name: str = STEP_NAME
    summary: str = "Delete the data table, only when empty or with --delete-data."

    def plan(self, context: Context) -> list[str]:
        """Say what `run` would do, calling nothing."""
        lines = [
            "Check that the AWS account is the one the saved file records.",
        ]
        if context.delete_data:
            lines.append(
                f"Delete the table {DATA_TABLE_NAME} with its history ({DELETE_DATA_FLAG} was"
                " given): turn its deletion protection off, delete it and wait for it to be gone."
            )
        else:
            lines.append(
                f"Delete the table {DATA_TABLE_NAME} only if it holds no item: turn its deletion"
                " protection off, delete it and wait for it to be gone. If it holds items, leave it"
                f" as it is, run the other steps, and end with exit 3; {DELETE_DATA_FLAG} deletes"
                " it."
            )
        return lines

    def run(self, context: Context) -> None:
        """Delete the table if it is empty or `--delete-data` was given, else leave it as it is.

        Raises:
            CheckRefused: The account guard refused. A table kept for its items is not raised
                here: its refusal is deferred to the end of the run (`Context.deferred`).
            WaitingOnWorld: The table is not gone within the limit.
            ProviderRefused: AWS refused.
        """
        guard(context)
        dynamodb = context.providers.aws.dynamodb()
        with aws_refusals(DATA_TABLE_STEP):
            table = _table(dynamodb)
            if table is None:
                context.out.line(f"The table {DATA_TABLE_NAME} is already gone.")
                return
            if table.get("TableStatus") != DELETING:
                if not context.delete_data and holds_items(dynamodb):
                    context.out.line(
                        f"Left the table {DATA_TABLE_NAME}, which holds items, as it is; the"
                        " other steps go on."
                    )
                    context.deferred.append(CheckRefused(kept_message(context.values.domain)))
                    context.data_table_kept = True
                    return
                try:
                    if table.get("DeletionProtectionEnabled"):
                        dynamodb.update_table(
                            TableName=DATA_TABLE_NAME, DeletionProtectionEnabled=False
                        )
                        context.out.line(
                            f"Turned the table {DATA_TABLE_NAME}'s deletion protection off."
                        )
                    dynamodb.delete_table(TableName=DATA_TABLE_NAME)
                except ClientError as error:
                    # Gone between the read and the delete, such as by the owner's own hand.
                    if aws_code(error) != _NOT_FOUND:
                        raise
                    context.out.line(f"The table {DATA_TABLE_NAME} is already gone.")
                    return
                context.out.line(f"Deleting the table {DATA_TABLE_NAME}.")
            wait_for(
                context,
                step=DATA_TABLE_STEP,
                done=lambda: _table(dynamodb) is None,
                interval=TABLE_INTERVAL,
                limit=TABLE_LIMIT,
                waiting=f"The table {DATA_TABLE_NAME} is still being deleted",
            )
        context.out.line(f"Deleted the table {DATA_TABLE_NAME}.")

    def state(self, context: Context) -> StageReport:
        """Say whether the data table is gone, reading only; its items are not read."""
        refused = guard_report(context, self.name)
        if refused is not None:
            return refused
        with aws_refusals(DATA_TABLE_STEP):
            table = _table(context.providers.aws.dynamodb())
        if table is None:
            return report(self.name, None)
        return report(
            self.name, f"The table {DATA_TABLE_NAME} is {table.get('TableStatus', 'there')}."
        )


STEP = DataTableStep()
