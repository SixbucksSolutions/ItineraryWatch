"""The teardown's `policies` step: the three scoped policies, once nothing holds them.

RFC 2119 keywords; the capitals are load-bearing. docs/setup-by-hand.md 9.7 as calls, E0.10-T03-S02:

- **The policies are the instance's own names** (`policies.POLICY_NAMES`), in the guarded
  account: the two execution policies first, then the boundary.
- **Every version that is not the default is deleted first**, since IAM refuses to delete a
  policy that has one, then the policy. A policy still attached stops the step with IAM's own
  words (`DeleteConflict`), exit 6.
- **It runs after the account guard** (D168), and **is idempotent**: a policy already gone is
  success, and so is one gone between its read and its delete. The `aws` stage's record is
  removed by `dns-and-worker`, once the certificate's validation record, the last of what that
  stage made, is gone (D176).

- **API Gateway's service-linked role is left, and said to be** (D160, D218, v0.11): the step says
  in one line, in its plan and in its run, that `AWSServiceRoleForAPIGateway` stays, and why. It
  is free, another API in the account MAY use it, and closing the account ends it. **The line is
  the step's, once per teardown**, since the role is IAM's and this step is the only one that
  deletes IAM's.

IAM's API reference: GetPolicy, ListPolicyVersions, DeletePolicyVersion and DeletePolicy
(https://docs.aws.amazon.com/IAM/latest/APIReference/API_DeletePolicy.html), whose missing policy
is `NoSuchEntity`.
"""

from dataclasses import dataclass
from typing import TYPE_CHECKING

from botocore.exceptions import ClientError

from itinerarywatch_infra.config import (
    CFN_EXEC_2_POLICY_NAME,
    CFN_EXEC_POLICY_NAME,
    PERMISSIONS_BOUNDARY_NAME,
)
from itinerarywatch_setup.stage_aws import API_GATEWAY_ROLE_NAME, policy_arn, policy_exists
from itinerarywatch_setup.undo import (
    aws_code,
    aws_refusals,
    guard,
    guard_report,
    report,
)

if TYPE_CHECKING:
    from itinerarywatch_setup.stages import Context, StageReport

STEP_NAME = "policies"
POLICIES_STEP = "teardown-policies"
# The order they are deleted in: what the bootstrap's role held, then the stacks' boundary.
DELETE_ORDER = (CFN_EXEC_POLICY_NAME, CFN_EXEC_2_POLICY_NAME, PERMISSIONS_BOUNDARY_NAME)
_GONE = "NoSuchEntity"
# What the plan and the run say of the role, in one line: why it stays (D160, the epic's "API
# Gateway's service-linked role is left, and said to be").
ROLE_STAYS = (
    f"API Gateway's service-linked role, {API_GATEWAY_ROLE_NAME}, is left: it is free, another API"
    " in the account MAY use it, and closing the account ends it."
)


@dataclass
class PoliciesStep:
    """`policies`: delete the three scoped policies, each with its other versions."""

    name: str = STEP_NAME
    summary: str = "Delete the scoped policies."

    def plan(self, context: Context) -> list[str]:  # noqa: ARG002 - The interface has it.
        """Say what `run` would do, calling nothing."""
        return [
            "Check that the AWS account is the one the saved file records.",
            (
                f"Delete the policies {', '.join(DELETE_ORDER)}, each after its versions that are"
                " not the default."
            ),
            ROLE_STAYS,
        ]

    def run(self, context: Context) -> None:
        """Delete each policy, its other versions first.

        Raises:
            CheckRefused: The account guard refused.
            ProviderRefused: IAM refused, such as for a policy still attached.
        """
        account = guard(context)
        iam = context.providers.aws.iam()
        with aws_refusals(POLICIES_STEP):
            for name in DELETE_ORDER:
                arn = policy_arn(account, name)
                try:
                    versions = iam.list_policy_versions(PolicyArn=arn).get("Versions", [])
                except ClientError as error:
                    if aws_code(error) != _GONE:
                        raise
                    context.out.line(f"The policy {name} is already gone.")
                    continue
                for version in versions:
                    if not version.get("IsDefaultVersion") and "VersionId" in version:
                        try:
                            iam.delete_policy_version(PolicyArn=arn, VersionId=version["VersionId"])
                        except ClientError as error:
                            if aws_code(error) != _GONE:
                                raise
                            continue
                        context.out.line(
                            f"Deleted the policy {name}'s version {version['VersionId']}."
                        )
                try:
                    iam.delete_policy(PolicyArn=arn)
                except ClientError as error:
                    if aws_code(error) != _GONE:
                        raise
                    context.out.line(f"The policy {name} is already gone.")
                    continue
                context.out.line(f"Deleted the policy {name}.")
        context.out.line(ROLE_STAYS)

    def state(self, context: Context) -> StageReport:
        """Say whether the three policies are gone, reading only."""
        refused = guard_report(context, self.name)
        if refused is not None:
            return refused
        account = context.saved.account_id or ""
        iam = context.providers.aws.iam()
        with aws_refusals(POLICIES_STEP):
            left = [name for name in DELETE_ORDER if policy_exists(iam, policy_arn(account, name))]
        return report(self.name, f"The policies left: {', '.join(left)}." if left else None)


STEP = PoliciesStep()
