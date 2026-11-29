"""The CDK app: ItineraryWatch's AWS infrastructure."""

from typing import TYPE_CHECKING

import aws_cdk as cdk

from itinerarywatch_infra.app_stack import AppStack
from itinerarywatch_infra.config import (
    NAME_PREFIX,
    PROJECT_TAG_KEY,
    PROJECT_TAG_VALUE,
    bootstrap_qualifier,
    deploy_role_config,
    environment,
)
from itinerarywatch_infra.deploy_role_stack import DeployRoleStack

if TYPE_CHECKING:
    from collections.abc import Mapping

APP_STACK_NAME = f"{NAME_PREFIX}-app"
DEPLOY_ROLE_STACK_NAME = f"{NAME_PREFIX}-deploy-role"


def build(context: Mapping[str, object] | None = None) -> cdk.App:
    """Build the app with both stacks, in `us-east-2`.

    `context` adds to the context the CDK CLI supplies; tests and callers MAY set the
    repository, the branch and the bootstrap qualifier through it.
    """
    app = cdk.App(context=dict(context) if context else None)
    env = environment()
    # Each stack gets its own synthesizer with the one qualifier, so that its bootstrap roles,
    # assets bucket and version parameter are ItineraryWatch's own (D46), even where cdk.json's
    # context is absent, as in the tests.
    qualifier = bootstrap_qualifier(app)
    AppStack(
        app,
        APP_STACK_NAME,
        env=env,
        synthesizer=cdk.DefaultStackSynthesizer(qualifier=qualifier),
    )
    DeployRoleStack(
        app,
        DEPLOY_ROLE_STACK_NAME,
        env=env,
        synthesizer=cdk.DefaultStackSynthesizer(qualifier=qualifier),
        config=deploy_role_config(app),
    )
    # Every resource that takes tags carries the project's tag (D46); each stack sets it on itself.
    cdk.Tags.of(app).add(PROJECT_TAG_KEY, PROJECT_TAG_VALUE)
    return app


if __name__ == "__main__":
    build().synth()
