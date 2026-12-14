"""The teardown's `bootstrap` step: its bucket emptied, its stack deleted, then its bucket.

RFC 2119 keywords; the capitals are load-bearing. docs/setup.md 9.6 as calls, E0.10-T03-S02:

- **The bootstrap is the instance's own**: the stack `CDKToolkit-<bootstrap_qualifier>`, and its
  staging bucket `cdk-<qualifier>-assets-<account>-<region>`, named exactly as the bootstrap
  template names it, in the guarded account, and **every S3 call names that account as the
  bucket's expected owner**.
- **The bucket is emptied first, every object version and delete marker, then the stack deleted
  and waited on, then the bucket deleted**: the template retains the bucket when its stack is
  deleted (`DeletionPolicy: Retain`), and S3 deletes only an empty bucket.
- **The container assets' repository needs nothing of its own**: the pinned CDK CLI's template
  gives it no retain policy, so the stack's delete deletes it, and ItineraryWatch pushes no image
  to it. Should the delete fail on it, the step stops with CloudFormation's words.
- **It runs after the account guard** (D168), and **is idempotent**: a bucket or a stack already
  gone is success.

AWS's API reference: S3's ListObjectVersions, DeleteObjects and DeleteBucket
(https://docs.aws.amazon.com/AmazonS3/latest/API/API_ListObjectVersions.html,
https://docs.aws.amazon.com/AmazonS3/latest/API/API_DeleteObjects.html,
https://docs.aws.amazon.com/AmazonS3/latest/API/API_DeleteBucket.html), whose missing bucket is
`NoSuchBucket`; the bootstrap template's bucket is the CDK CLI's
`lib/api/bootstrap/bootstrap-template.yaml`, at the pinned version.
"""

from dataclasses import dataclass
from typing import TYPE_CHECKING

from botocore.exceptions import ClientError

from itinerarywatch_setup.errors import ProviderRefused
from itinerarywatch_setup.stage_aws import AWS, TOOLKIT_STACK_PREFIX
from itinerarywatch_setup.undo import (
    aws_code,
    aws_refusals,
    delete_stack,
    guard,
    guard_report,
    report,
    stack_left,
)

if TYPE_CHECKING:
    from mypy_boto3_s3 import S3Client
    from mypy_boto3_s3.type_defs import ObjectIdentifierTypeDef

    from itinerarywatch_setup.stages import Context, StageReport

STEP_NAME = "bootstrap"
BOOTSTRAP_STEP = "teardown-bootstrap"
BUCKET_STEP = "teardown-bootstrap-bucket"
BOOTSTRAP_LIMIT = 900.0
# DeleteObjects takes at most 1000 keys a call (its page), and ListObjectVersions gives at most
# 1000 a page.
OBJECTS_PER_CALL = 1000
# Pages emptied at most, so that no bucket holds a run for ever.
_PAGES_MAX = 10000
_NO_BUCKET = "NoSuchBucket"


def toolkit_stack(context: Context) -> str:
    """Return the bootstrap's stack's name, `CDKToolkit-<qualifier>`."""
    return f"{TOOLKIT_STACK_PREFIX}{context.values.bootstrap_qualifier}"


def staging_bucket(context: Context, account: str) -> str:
    """Return the bootstrap's staging bucket's name, as the bootstrap template names it."""
    qualifier = context.values.bootstrap_qualifier
    return f"cdk-{qualifier}-assets-{account}-{context.values.aws_region}"


def _page(s3: S3Client, bucket: str, account: str) -> list[ObjectIdentifierTypeDef] | None:
    """Return the first page's versions and delete markers, or `None` when there is no bucket."""
    try:
        answer = s3.list_object_versions(
            Bucket=bucket, MaxKeys=OBJECTS_PER_CALL, ExpectedBucketOwner=account
        )
    except ClientError as error:
        if aws_code(error) == _NO_BUCKET:
            return None
        raise
    found: list[ObjectIdentifierTypeDef] = [
        {"Key": each["Key"], "VersionId": each["VersionId"]}
        for each in [*answer.get("Versions", []), *answer.get("DeleteMarkers", [])]
        if "Key" in each and "VersionId" in each
    ]
    return found


def empty_bucket(context: Context, bucket: str, account: str) -> bool:
    """Delete every object version and delete marker of `bucket`; say whether the bucket exists.

    Raises:
        ClientError: AWS refused.
        ProviderRefused: S3 refused one of the objects, or the bucket did not empty within its
            page limit.
    """
    s3 = context.providers.aws.s3()
    deleted = 0
    for _ in range(_PAGES_MAX):
        objects = _page(s3, bucket, account)
        if objects is None:
            return False
        if not objects:
            if deleted:
                context.out.line(f"Emptied the bucket {bucket}: {deleted} versions deleted.")
            return True
        answer = s3.delete_objects(
            Bucket=bucket,
            Delete={"Objects": objects, "Quiet": True},
            ExpectedBucketOwner=account,
        )
        errors = answer.get("Errors", [])
        if errors:
            first = errors[0]
            words = (
                f"It did not delete {first.get('Key', 'an object')} from {bucket}:"
                f" {first.get('Message', 'it gave no message')} ({first.get('Code', 'no code')})."
            )
            raise ProviderRefused(AWS, BUCKET_STEP, words)
        deleted += len(objects)
    words = f"The bucket {bucket} did not empty within {_PAGES_MAX} pages."
    raise ProviderRefused(AWS, BUCKET_STEP, words)


@dataclass
class BootstrapStep:
    """`bootstrap`: the bootstrap's bucket emptied, its stack deleted, then its bucket."""

    name: str = STEP_NAME
    summary: str = "Delete the CDK bootstrap, its bucket emptied."

    def plan(self, context: Context) -> list[str]:
        """Say what `run` would do, calling nothing."""
        qualifier = context.values.bootstrap_qualifier
        region = context.values.aws_region
        return [
            "Check that the AWS account is the one the saved file records.",
            (
                f"Empty the bucket cdk-{qualifier}-assets-<account>-{region}, every version and"
                " delete marker."
            ),
            (
                f"Delete the stack {toolkit_stack(context)} and wait up to"
                f" {BOOTSTRAP_LIMIT / 60:.0f} minutes for it to be gone."
            ),
            "Delete the bucket, which the stack's delete retains.",
        ]

    def run(self, context: Context) -> None:
        """Empty the staging bucket, delete the bootstrap's stack, then delete the bucket.

        Raises:
            CheckRefused: The account guard refused.
            WaitingOnWorld: The stack is changing, or its delete is not done within the limit.
            ProviderRefused: AWS refused, or the stack's delete failed.
        """
        account = guard(context)
        bucket = staging_bucket(context, account)
        with aws_refusals(BUCKET_STEP):
            exists = empty_bucket(context, bucket, account)
        delete_stack(context, toolkit_stack(context), step=BOOTSTRAP_STEP, limit=BOOTSTRAP_LIMIT)
        if not exists:
            context.out.line(f"The bucket {bucket} is already gone.")
            return
        with aws_refusals(BUCKET_STEP):
            # Nothing writes to it once Actions are off; should S3 still find it not empty, its
            # refusal stops the step, and a run again empties it first.
            try:
                context.providers.aws.s3().delete_bucket(Bucket=bucket, ExpectedBucketOwner=account)
            except ClientError as error:
                if aws_code(error) != _NO_BUCKET:
                    raise
        context.out.line(f"Deleted the bucket {bucket}.")

    def state(self, context: Context) -> StageReport:
        """Say whether the bootstrap's stack and its bucket are gone, reading only."""
        refused = guard_report(context, self.name)
        if refused is not None:
            return refused
        account = context.saved.account_id or ""
        bucket = staging_bucket(context, account)
        with aws_refusals(BOOTSTRAP_STEP):
            left = stack_left(context, toolkit_stack(context))
            if left is None and _page(context.providers.aws.s3(), bucket, account) is not None:
                left = f"The bucket {bucket} is still there."
        return report(self.name, left)


STEP = BootstrapStep()
