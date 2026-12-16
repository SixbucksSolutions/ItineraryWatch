"""The `ses` stage: the admin's address made an SES identity, for its owner to verify.

RFC 2119 keywords; the capitals are load-bearing. docs/epics/v0.10.md ("The stages", 6) is its
design, and docs/setup-by-hand.md 6.1 the step it takes in the owner's place:

- **The address is `admin_email`, lower-cased where it enters** (D164, D175): SES matches an
  address as written, and ItineraryWatch stores it lower-cased. **When `admin_email` changes, the
  new address is made an identity as well**: the command makes identities and removes none, and the
  teardown deletes every one it made (E0.11-T01-S02).
- **Every write is preceded by the account guard** (D168): the account the `aws` stage recorded,
  and no other. With no account recorded yet, the stage stops before any AWS call, as the
  `github` stage does (D187). `stage_aws.guarded_account` is the guard (D191, 3).
- **The identity is made once**: one that is already there is left as it is. **The record holds
  `address_identity_created` only when this command made it**, so that `teardown` deletes only
  an identity the command made (E0.10-T03-S02), and **`address_identities`, every lower-cased
  address it made, in the order made and with none twice**, beside it (D190, 3; E0.11-T01-S02), in
  the owner's saved file only. A record is a flat object of scalars (`saved.StageRecord`), so the
  addresses are one string joined by spaces; `recorded_identities` is the one reader of it, for
  this stage and for the teardown. **A record from before E0.11-T01-S02 holds one `address_identity`
  instead, or only the flag**: `recorded_identities` reads those as before, and the next identity
  made carries the old `address_identity` into `address_identities`. **The flag alone names no
  address**, so one made for an earlier `admin_email` under it is not known, and is not carried.
- **Clicking SES's link is the owner's step**: while the address is not verified, the stage exits
  at once with the "owner" code (5) and says exactly what to do (D167).
- **No message names the address** (D92): it is the owner's own `admin_email`.

AWS's documentation, for each call used (read 2026-12-13):

- `GetEmailIdentity`, which answers `VerifiedForSendingStatus`, and `NotFoundException` for an
  identity that is not there:
  https://docs.aws.amazon.com/ses/latest/APIReference-V2/API_GetEmailIdentity.html
- `CreateEmailIdentity`, with `EmailIdentity` and `Tags`, which emails an address a link, and
  answers `AlreadyExistsException` for one that is there:
  https://docs.aws.amazon.com/ses/latest/APIReference-V2/API_CreateEmailIdentity.html
"""

import contextlib
from typing import TYPE_CHECKING

from botocore.exceptions import BotoCoreError, ClientError

from itinerarywatch_infra.config import PROJECT_TAG_KEY, PROJECT_TAG_VALUE
from itinerarywatch_setup.errors import CheckRefused, ProviderRefused, WaitingOnOwner
from itinerarywatch_setup.stage_aws import guarded_account
from itinerarywatch_setup.stages import StageReport, StageState

if TYPE_CHECKING:
    from collections.abc import Iterator, Mapping

    from mypy_boto3_sesv2 import SESV2Client
    from mypy_boto3_sesv2.type_defs import GetEmailIdentityResponseTypeDef

    from itinerarywatch_setup.stages import Context

STAGE_NAME = "ses"
AWS = "AWS"
# The record's key that says this command made the admin's address identity; `teardown` deletes
# the identity only when it is true (E0.10-T03-S02).
ADDRESS_IDENTITY_CREATED = "address_identity_created"
# The record's key that held the one address identity this command made, lower-cased, beside the
# flag (D190, 3). A record written before E0.11-T01-S02 still has it, and `recorded_identities`
# still reads it; nothing writes it now.
ADDRESS_IDENTITY = "address_identity"
# The record's key that holds every address identity this command made, lower-cased, in the order
# made and with none twice, joined by one space: a record's values are scalars. No address SES
# takes unquoted holds a space, so the join loses none. `teardown` deletes exactly these. They are
# in the owner's saved file only, and MUST NOT be printed outside the owner's own terminal.
ADDRESS_IDENTITIES = "address_identities"
# The steps a refusal or a wait names.
STEP_GUARD = "ses-account-guard"
STEP_IDENTITY = "ses-address-identity"
STEP_LINK = "ses-link"
_NOT_FOUND = "NotFoundException"
_ALREADY_EXISTS = "AlreadyExistsException"


def aws_words(error: ClientError) -> str:
    """Return AWS's own message for a refusal, with its code and its operation; no credential."""
    detail = error.response.get("Error", {})
    code = detail.get("Code") or "an error with no code"
    message = detail.get("Message") or "It gave no message."
    return f"{message} ({code}, at {error.operation_name})"


def error_code(error: ClientError) -> str:
    """Return the code of AWS's refusal, or an empty string."""
    return error.response.get("Error", {}).get("Code", "")


@contextlib.contextmanager
def aws_refusals(step: str) -> Iterator[None]:
    """Stop the command with AWS's words and the step on a refusal not handled inside (D171)."""
    try:
        yield
    except ClientError as error:
        raise ProviderRefused(AWS, step, aws_words(error)) from None
    except BotoCoreError as error:
        raise ProviderRefused(AWS, step, f"{type(error).__name__}: {error}") from None


def read_identity(sesv2: SESV2Client, identity: str) -> GetEmailIdentityResponseTypeDef | None:
    """Return SES's view of `identity`, or `None` when it is not an identity.

    Raises:
        ClientError: SES refused, other than with `NotFoundException`.
    """
    try:
        return sesv2.get_email_identity(EmailIdentity=identity)
    except ClientError as error:
        if error_code(error) == _NOT_FOUND:
            return None
        raise


def recorded_identities(record: Mapping[str, object], fallback: str | None) -> list[str]:
    """Return the address identities the command made, lower-cased, in the order made.

    The one reader of the record's identities, for the stage and the teardown. `address_identities`
    is read first-to-last; a record from before E0.11-T01-S02 holds `address_identity` (placed
    first, as it was made first) or only the flag, whose address is `fallback`, `admin_email` as
    the teardown's old rule had it (D190, 3). **None is returned unless the record says the
    command made one**; an identity the command did not make is never listed.

    Args:
        record: The `ses` stage's record.
        fallback: The address a record with only the flag stands for, or `None` for none.
    """
    names: list[str] = []
    made = record.get(ADDRESS_IDENTITY_CREATED) is True
    legacy = record.get(ADDRESS_IDENTITY)
    if made and isinstance(legacy, str) and legacy:
        names.append(legacy.lower())
    listed = record.get(ADDRESS_IDENTITIES)
    if isinstance(listed, str):
        names.extend(name.lower() for name in listed.split())
    if made and not names and fallback:
        names.append(fallback.lower())
    return list(dict.fromkeys(names))


def _link_message() -> str:
    return (
        "SES has emailed a verification link to the admin's address (admin_email). Open that"
        " email and click the link within 24 hours, then run the command again. If the link has"
        " lapsed, send it again from the identity's page in SES's console (Send verification"
        " email), then click it."
    )


class SesStage:
    """`ses`: the admin's address, lower-cased, made an SES identity (docs/epics/v0.10.md, 6)."""

    name: str = STAGE_NAME
    summary: str = "Make the admin's address an SES identity, for the owner to verify."
    description: str = (
        "Make admin_email, lower-cased, an SES identity in the instance's region, tagged as the"
        " project's, unless it already is one.\n"
        "SES emails it a link: until its owner clicks it, the stage stops with exit code 5 and"
        " says what to do.\n"
        "It needs the aws stage done, and acts only as the AWS account that stage recorded."
    )

    def check(self, context: Context) -> None:
        """Pass: the `aws` stage's check covers the sign-in and the account, and SES has no other.

        A first run's check runs before `aws` has recorded the account, so nothing here MAY depend
        on that record (`stages.Stage.check`).
        """

    def plan(self, context: Context) -> list[str]:
        """Return what `run` would do, one line each, calling no provider."""
        region = context.values.aws_region
        return [
            "Check that AWS signs in to the account the aws stage recorded.",
            (
                f"Make admin_email, lower-cased, an SES identity in {region}, tagged"
                f" {PROJECT_TAG_KEY}={PROJECT_TAG_VALUE}, unless it already is one."
            ),
            "Stop with exit code 5 until its owner has clicked SES's link.",
        ]

    def run(self, context: Context) -> None:
        """Guard, make the identity unless it is there, and stop until it is verified.

        Raises:
            CheckRefused: The account guard refused.
            WaitingOnOwner: The address is not verified yet (exit 5).
            ProviderRefused: SES refused.
        """
        guarded_account(context)
        address = context.values.admin_email
        sesv2 = context.providers.aws.sesv2()
        record = context.record(STAGE_NAME)
        with aws_refusals(STEP_IDENTITY):
            identity = read_identity(sesv2, address)
            if identity is None:
                verified = self._create(context, sesv2, address, record)
            else:
                context.out.line("The admin's address is already an SES identity.")
                verified = identity.get("VerifiedForSendingStatus") is True
        if not verified:
            raise WaitingOnOwner(STEP_LINK, _link_message())
        context.out.line("The admin's address is verified in SES.")

    def _create(
        self,
        context: Context,
        sesv2: SESV2Client,
        address: str,
        record: dict[str, str | int | bool | None],
    ) -> bool:
        # Returns whether the address is verified. One made between the read and the create, as
        # by a second run at once, is read again and not counted as this command's.
        try:
            answer = sesv2.create_email_identity(
                EmailIdentity=address,
                Tags=[{"Key": PROJECT_TAG_KEY, "Value": PROJECT_TAG_VALUE}],
            )
        except ClientError as error:
            if error_code(error) != _ALREADY_EXISTS:
                raise
            identity = read_identity(sesv2, address)
            return identity is not None and identity.get("VerifiedForSendingStatus") is True
        # Every one made before is kept, an old record's `address_identity` among them, so that
        # a changed `admin_email` never makes the teardown forget the earlier one.
        made = [*recorded_identities(record, None), address.lower()]
        record[ADDRESS_IDENTITY_CREATED] = True
        record[ADDRESS_IDENTITIES] = " ".join(dict.fromkeys(made))
        record.pop(ADDRESS_IDENTITY, None)
        context.save()
        context.out.line("Made the admin's address an SES identity; SES has emailed it a link.")
        return answer.get("VerifiedForSendingStatus") is True

    def state(self, context: Context) -> StageReport:
        """Say whether the admin's address is a verified SES identity, reading only.

        Raises:
            ProviderRefused: AWS refused a read.
        """
        if context.saved.account_id is None:
            return self._not_done("Not run yet: the aws stage has not recorded the account.")
        try:
            guarded_account(context)
        except CheckRefused as refusal:
            return self._not_done(str(refusal))
        with aws_refusals(STEP_IDENTITY):
            identity = read_identity(context.providers.aws.sesv2(), context.values.admin_email)
        if identity is None:
            return self._not_done("The admin's address is not an SES identity yet.")
        if identity.get("VerifiedForSendingStatus") is not True:
            return self._not_done("The admin's address is not verified yet: click SES's link.")
        return StageReport(self.name, StageState.DONE)

    def _not_done(self, detail: str) -> StageReport:
        return StageReport(self.name, StageState.NOT_DONE, detail)


STAGE = SesStage()
