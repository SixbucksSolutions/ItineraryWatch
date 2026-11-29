"""The CDK app: ItineraryWatch's AWS infrastructure."""

from typing import TYPE_CHECKING

import aws_cdk as cdk

from itinerarywatch_infra.app_stack import AppStack
from itinerarywatch_infra.config import deploy_role_config, environment
from itinerarywatch_infra.deploy_role_stack import DeployRoleStack

if TYPE_CHECKING:
    from collections.abc import Mapping


def build(context: Mapping[str, object] | None = None) -> cdk.App:
    """Build the app with both stacks, in `us-east-2`.

    `context` adds to the context the CDK CLI supplies; tests and callers MAY set the
    repository, the branch and the bootstrap qualifier through it.
    """
    app = cdk.App(context=dict(context) if context else None)
    env = environment()
    AppStack(app, "ItineraryWatchApp", env=env)
    DeployRoleStack(app, "ItineraryWatchDeployRole", env=env, config=deploy_role_config(app))
    return app


if __name__ == "__main__":
    build().synth()
