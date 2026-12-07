"""The CDK app: ItineraryWatch's AWS infrastructure."""

from typing import TYPE_CHECKING

import aws_cdk as cdk

from itinerarywatch_infra.app_stack import AppStack
from itinerarywatch_infra.config import (
    CONTEXT_PERMISSIONS_BOUNDARY,
    NAME_PREFIX,
    PERMISSIONS_BOUNDARY_NAME,
    PROJECT_TAG_KEY,
    PROJECT_TAG_VALUE,
    Instance,
    deploy_role_config,
    environment,
    instance_from_environment,
)
from itinerarywatch_infra.deploy_role_stack import DeployRoleStack

if TYPE_CHECKING:
    from collections.abc import Mapping

APP_STACK_NAME = f"{NAME_PREFIX}-app"
DEPLOY_ROLE_STACK_NAME = f"{NAME_PREFIX}-deploy-role"


def build(context: Mapping[str, object] | None = None, instance: Instance | None = None) -> cdk.App:
    """Build the app with both stacks, in the instance's region.

    `instance` is the instance's values; with none, they are read and checked from the
    environment variable `ITINERARYWATCH_INSTANCE`, and synthesis stops, naming it or the value at
    fault, when it is not set or a value is missing or malformed (D147, 6). `context` adds to the
    context the CDK CLI supplies; tests and callers MAY set the branch through it.
    """
    if instance is None:
        instance = instance_from_environment()
    app = cdk.App(context=dict(context) if context else None)
    # Every IAM role in every stack carries the `itinerarywatch-boundary` permissions boundary
    # (D47). CDK's own context key does it: each stack reads it and applies the boundary to each
    # `AWS::IAM::Role`, its own and those made by lower-level constructs. It is set here, not in
    # cdk.json, so that it holds in the tests too and no caller can turn it off.
    app.node.set_context(CONTEXT_PERMISSIONS_BOUNDARY, {"name": PERMISSIONS_BOUNDARY_NAME})
    env = environment(instance)
    # Each stack gets its own synthesizer with the instance's one qualifier, so that its bootstrap
    # roles, assets bucket and version parameter are the instance's own (D46).
    qualifier = instance.bootstrap_qualifier
    config = deploy_role_config(app, instance)
    # The history role trusts the same repository and branch as the deploy role, by the same
    # immutable subject (D50, D51).
    AppStack(
        app,
        APP_STACK_NAME,
        synthesizer=cdk.DefaultStackSynthesizer(qualifier=qualifier),
        github_subject=config.github_subject,
        instance=instance,
    )
    DeployRoleStack(
        app,
        DEPLOY_ROLE_STACK_NAME,
        env=env,
        synthesizer=cdk.DefaultStackSynthesizer(qualifier=qualifier),
        config=config,
    )
    # Every resource that takes tags carries the project's tag (D46); each stack sets it on itself.
    cdk.Tags.of(app).add(PROJECT_TAG_KEY, PROJECT_TAG_VALUE)
    return app


if __name__ == "__main__":
    build().synth()
