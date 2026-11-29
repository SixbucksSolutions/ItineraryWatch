"""The application stack."""

from typing import TYPE_CHECKING

from aws_cdk import Acknowledgment, Environment, IStackSynthesizer, Stack, Validations

from itinerarywatch_infra.config import PROJECT_TAG_KEY, PROJECT_TAG_VALUE

if TYPE_CHECKING:
    from constructs import Construct


class AppStack(Stack):
    """ItineraryWatch's application stack, empty for now.

    Later stories add the Rust Lambda functions, the table, the scheduler and the rest of the
    backend (D34, D37), so that a deploy through the deploy role has something real to apply.
    """

    def __init__(
        self,
        scope: Construct,
        construct_id: str,
        *,
        env: Environment,
        synthesizer: IStackSynthesizer,
    ) -> None:
        """Create the stack in `env`, bootstrapped as `synthesizer` says."""
        super().__init__(
            scope,
            construct_id,
            env=env,
            synthesizer=synthesizer,
            tags={PROJECT_TAG_KEY: PROJECT_TAG_VALUE},
        )
        # CloudFormation refuses a template with no resources, but the CDK CLI skips deploying a
        # stack that has none, so the validation finding is acknowledged until a story adds one.
        Validations.of(self).acknowledge(
            Acknowledgment(
                id="CloudFormation-Validate::F0001",
                reason="The stack is empty on purpose; later stories add its resources.",
            ),
        )
