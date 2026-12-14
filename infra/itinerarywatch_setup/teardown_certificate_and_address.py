"""The teardown's `certificate-and-address` step: the API's certificate and the admin's address.

RFC 2119 keywords; the capitals are load-bearing. docs/setup.md 9.4 as calls, E0.10-T03-S02,
within D190 (3):

- **The certificate is exactly the one the `aws` stage recorded** (`certificate_arn`), and no
  other; with none recorded there is nothing to delete. ACM refuses while the API's domain still
  uses it, which the application stack's step deleted.
- **The address identity is deleted only when the `ses` stage made it**: its record holds
  `address_identity_created: True`. **The one deleted is the record's `address_identity`**, and
  `admin_email` only when the flag is there and no address is recorded (D190, 3). **An identity
  the command did not make is never deleted.** SES's domain identity went with the application
  stack.
- **It runs after the account guard** (D168), and **is idempotent**: a certificate or an identity
  already gone is success. **Once the address is undone, the `ses` stage's record is removed**
  (D176); the `aws` stage's is removed by the policies' step, its last.

AWS's API reference: ACM's DeleteCertificate
(https://docs.aws.amazon.com/acm/latest/APIReference/API_DeleteCertificate.html), whose errors
include `ResourceNotFoundException` and `ResourceInUseException`; SES's DeleteEmailIdentity and
GetEmailIdentity (https://docs.aws.amazon.com/ses/latest/APIReference-V2/API_DeleteEmailIdentity.html,
https://docs.aws.amazon.com/ses/latest/APIReference-V2/API_GetEmailIdentity.html), whose missing
identity is `NotFoundException`.
"""

from dataclasses import dataclass
from typing import TYPE_CHECKING

from botocore.exceptions import ClientError

from itinerarywatch_setup.stage_aws import CERTIFICATE_ARN
from itinerarywatch_setup.stage_aws import STAGE_NAME as AWS_STAGE
from itinerarywatch_setup.undo import (
    aws_code,
    aws_refusals,
    forget_stage,
    guard,
    guard_report,
    report,
)

if TYPE_CHECKING:
    from itinerarywatch_setup.stages import Context, StageReport

STEP_NAME = "certificate-and-address"
CERTIFICATE_STEP = "teardown-certificate"
ADDRESS_STEP = "teardown-address"
# The `ses` stage's record and its keys (E0.10-T03-S01; D190, 3).
SES_STAGE = "ses"
ADDRESS_IDENTITY_CREATED = "address_identity_created"
ADDRESS_IDENTITY = "address_identity"
_CERTIFICATE_GONE = "ResourceNotFoundException"
_IDENTITY_GONE = "NotFoundException"


def recorded_certificate(context: Context) -> str | None:
    """Return the certificate's ARN the `aws` stage recorded, or `None`."""
    arn = context.saved.stages.get(AWS_STAGE, {}).get(CERTIFICATE_ARN)
    return arn if isinstance(arn, str) and arn else None


def address_to_delete(context: Context) -> str | None:
    """Return the address identity the `ses` stage made, lower-cased, or `None` (D190, 3).

    The record's `address_identity`; `admin_email` only when the record says one was made and
    names none; `None` when the record does not say the command made one.
    """
    record = context.saved.stages.get(SES_STAGE, {})
    if record.get(ADDRESS_IDENTITY_CREATED) is not True:
        return None
    recorded = record.get(ADDRESS_IDENTITY)
    address = recorded if isinstance(recorded, str) and recorded else context.values.admin_email
    return address.lower()


@dataclass
class CertificateAndAddressStep:
    """`certificate-and-address`: the recorded certificate and the address SES verified."""

    name: str = STEP_NAME
    summary: str = "Delete the API's certificate and the verified address."

    def plan(self, context: Context) -> list[str]:  # noqa: ARG002 - The interface has it.
        """Say what `run` would do, calling nothing."""
        return [
            "Check that the AWS account is the one the saved file records.",
            "Delete the API's certificate the aws stage recorded, if it recorded one.",
            (
                "Delete the address identity the ses stage made, only if its record says it made"
                " one; then remove the ses stage's record from the saved file."
            ),
        ]

    def run(self, context: Context) -> None:
        """Delete the recorded certificate and the address the `ses` stage made.

        Raises:
            CheckRefused: The account guard refused.
            ProviderRefused: AWS refused, such as ACM while the certificate is still in use.
        """
        guard(context)
        arn = recorded_certificate(context)
        if arn is None:
            context.out.line("No API certificate is recorded, so none is deleted.")
        else:
            with aws_refusals(CERTIFICATE_STEP):
                try:
                    context.providers.aws.acm().delete_certificate(CertificateArn=arn)
                except ClientError as error:
                    if aws_code(error) != _CERTIFICATE_GONE:
                        raise
                    context.out.line(f"The certificate {arn} is already gone.")
                else:
                    context.out.line(f"Deleted the certificate {arn}.")
        address = address_to_delete(context)
        if address is None:
            context.out.line(
                "The ses stage's record does not say it made an address identity, so none is"
                " deleted."
            )
        else:
            with aws_refusals(ADDRESS_STEP):
                try:
                    context.providers.aws.sesv2().delete_email_identity(EmailIdentity=address)
                except ClientError as error:
                    if aws_code(error) != _IDENTITY_GONE:
                        raise
                    context.out.line(f"The address identity {address} is already gone.")
                else:
                    context.out.line(f"Deleted the address identity {address}.")
        forget_stage(context, SES_STAGE)

    def state(self, context: Context) -> StageReport:
        """Say whether the recorded certificate and the address the command made are gone."""
        refused = guard_report(context, self.name)
        if refused is not None:
            return refused
        arn = recorded_certificate(context)
        if arn is not None:
            with aws_refusals(CERTIFICATE_STEP):
                try:
                    context.providers.aws.acm().describe_certificate(CertificateArn=arn)
                except ClientError as error:
                    if aws_code(error) != _CERTIFICATE_GONE:
                        raise
                else:
                    return report(self.name, f"The certificate {arn} is still there.")
        address = address_to_delete(context)
        if address is not None:
            with aws_refusals(ADDRESS_STEP):
                try:
                    context.providers.aws.sesv2().get_email_identity(EmailIdentity=address)
                except ClientError as error:
                    if aws_code(error) != _IDENTITY_GONE:
                        raise
                else:
                    return report(self.name, f"The address identity {address} is still there.")
        return report(self.name, None)


STEP = CertificateAndAddressStep()
