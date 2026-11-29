# ItineraryWatch infrastructure

RFC 2119 keywords; the capitals are load-bearing.

This is ItineraryWatch's AWS infrastructure, defined with the AWS CDK in Python (D38). Every
resource MUST be in `us-east-2` (D39), and `us-east-1` MUST NOT be used.

## What is here

| Stack | Holds |
|---|---|
| `ItineraryWatchApp` | The application. It is empty for now; later stories add the Rust Lambda functions, the table and the scheduler (D34, D37) |
| `ItineraryWatchDeployRole` | GitHub's OIDC provider for `token.actions.githubusercontent.com`, and the role `itinerarywatch-github-deploy`, which only this repository's `main` branch MAY assume |

- **The role's trust policy** accepts `sts:AssumeRoleWithWebIdentity` only when the token's `aud` is
  `sts.amazonaws.com` and its `sub` is exactly `repo:SixbucksSolutions/ItineraryWatch:ref:refs/heads/main`,
  both compared with `StringEquals`. No wildcard is used.
- **The role's one permission** is `sts:AssumeRole` and `sts:TagSession` on the four roles `cdk bootstrap`
  creates in this account and region: `cdk-<qualifier>-{deploy,file-publishing,image-publishing,lookup}-role-<account>-us-east-2`.
  The bootstrap's own deploy role holds the permissions to change resources, so this role holds none.
- **Its sessions last one hour** at most.
- **The account comes from the environment**: the CDK CLI reads it from the caller's credentials at
  deploy time. Nothing of Terry's account is in the repository.

## Pinned versions

**Every dependency MUST be pinned to an exact version.** The Python ones are in `pyproject.toml` and
`uv.lock`. The CDK CLI is an npm package, run through `npx` and kept out of the repository's
`package.json`, so its version is written here and in `.github/workflows/infra.yml`; **the two MUST
agree.**

| Tool | Version | Where it is pinned |
|---|---|---|
| CDK CLI (`aws-cdk` on npm) | 2.1149.0 | This file and `.github/workflows/infra.yml` (`CDK_CLI_VERSION`) |
| `aws-cdk-lib` | 2.278.0 | `pyproject.toml`, `uv.lock` |
| `constructs` | 10.8.1 | `pyproject.toml`, `uv.lock` |
| Python | 3.14 | `.python-version` |
| `uv` | 0.13.10 | `.github/workflows/infra.yml` |
| `ruff`, `mypy`, `pytest` | 0.17.6, 2.4.1, 9.2.0 | `pyproject.toml`, `uv.lock` |

## Run the checks

**Run these from `infra/`.** CI runs the same on each pull request (`.github/workflows/infra.yml`),
and a finding MUST fail it (D30).

```bash
uv sync --locked
uv run ruff check
uv run ruff format --check
uv run mypy --strict
uv run pytest
AWS_EC2_METADATA_DISABLED=true npx --yes aws-cdk@2.1149.0 synth
```

- **`cdk synth` makes no AWS call** and needs no credential. `AWS_EC2_METADATA_DISABLED` stops the
  CDK CLI from looking for credentials on an EC2 instance's metadata service; without it, on such a
  host, the CLI MAY resolve an account through that service.
- **An agent MUST NOT run `cdk bootstrap`, `cdk deploy`, `cdk diff` or `cdk destroy`**, and no AWS
  credential of Terry's MAY be on the agent host (D43).
- **`ruff` runs with its full rule set**, and each rule turned off is listed in `pyproject.toml` with
  its reason (D30).

## The one-time bootstrap, run by Terry from his laptop

**Terry MUST run this himself, from his laptop with his own AWS CLI** (D43). It MUST NOT be run on
the agent host. After it, every deploy goes through GitHub's OIDC to the role below (D44), and no
AWS key is stored anywhere.

**Needs:** the AWS CLI configured for Terry's account with permission to create IAM roles, an OIDC
provider, an S3 bucket and an ECR repository; Node.js at the version in `.nvmrc`; `uv`; and the `gh`
CLI signed in to GitHub.

### 1. Check the identity

**Check that the account is the one meant before anything is created.**

PowerShell:

```powershell
aws sts get-caller-identity
$AccountId = aws sts get-caller-identity --query Account --output text
$env:AWS_REGION = "us-east-2"
```

bash:

```bash
aws sts get-caller-identity
ACCOUNT_ID=$(aws sts get-caller-identity --query Account --output text)
export AWS_REGION=us-east-2
```

### 2. Install the dependencies

PowerShell:

```powershell
Set-Location infra
uv sync --locked
```

bash:

```bash
cd infra
uv sync --locked
```

### 3. Bootstrap the account and region

**This creates the `CDKToolkit` stack in `us-east-2`**: an S3 bucket for assets, an ECR repository
for images, an SSM parameter holding the bootstrap's version, and five IAM roles (`cdk-hnb659fds-deploy-role-...`,
`-file-publishing-role-...`, `-image-publishing-role-...`, `-lookup-role-...` and `-cfn-exec-role-...`).
The qualifier is the default, `hnb659fds`.

PowerShell:

```powershell
npx --yes aws-cdk@2.1149.0 bootstrap "aws://$AccountId/us-east-2"
```

bash:

```bash
npx --yes aws-cdk@2.1149.0 bootstrap "aws://${ACCOUNT_ID}/us-east-2"
```

### 4. Deploy the deploy-role stack

**This creates GitHub's OIDC provider and the role.** The CDK CLI shows the IAM changes and asks
for approval; Terry reads them, then answers `y`. The stack's output `DeployRoleArn` is the role's ARN.

PowerShell and bash:

```bash
npx --yes aws-cdk@2.1149.0 deploy ItineraryWatchDeployRole
```

### 5. Read the role ARN

PowerShell:

```powershell
$RoleArn = aws cloudformation describe-stacks --stack-name ItineraryWatchDeployRole --region us-east-2 --query "Stacks[0].Outputs[?OutputKey=='DeployRoleArn'].OutputValue" --output text
$RoleArn
```

bash:

```bash
ROLE_ARN=$(aws cloudformation describe-stacks --stack-name ItineraryWatchDeployRole --region us-east-2 --query "Stacks[0].Outputs[?OutputKey=='DeployRoleArn'].OutputValue" --output text)
echo "$ROLE_ARN"
```

### 6. Set the two repository variables

**They MUST be GitHub Actions variables, not secrets**: neither is a secret, and a variable stays
readable in the workflow logs that need it. The deploy workflow (E0.2-T02-S01) reads
`AWS_ACCOUNT_ID` and `AWS_DEPLOY_ROLE_ARN`.

PowerShell:

```powershell
gh variable set AWS_ACCOUNT_ID --repo SixbucksSolutions/ItineraryWatch --body $AccountId
gh variable set AWS_DEPLOY_ROLE_ARN --repo SixbucksSolutions/ItineraryWatch --body $RoleArn
```

bash:

```bash
gh variable set AWS_ACCOUNT_ID --repo SixbucksSolutions/ItineraryWatch --body "$ACCOUNT_ID"
gh variable set AWS_DEPLOY_ROLE_ARN --repo SixbucksSolutions/ItineraryWatch --body "$ROLE_ARN"
```

**In the web interface instead:** the repository, then Settings, then Secrets and variables, then
Actions, then the Variables tab, then New repository variable. Add each name and its value there.

## For a self-hoster

**A self-hosted instance (D3) needs its own AWS account and runs the same steps.** What changes is
CDK context, set in the `context` block of `cdk.json` or with `-c key=value` on the command line:

| Context key | Default | Change it to |
|---|---|---|
| `githubRepository` | `SixbucksSolutions/ItineraryWatch` | The `owner/name` of the self-hoster's repository |
| `githubBranch` | `main` | The one branch allowed to deploy |
| `bootstrapQualifier` | `hnb659fds` | The qualifier given to `cdk bootstrap --qualifier`, if it was not the default |
| `githubOidcProviderArn` | None | The ARN of GitHub's OIDC provider, if the account already has one: an account holds one provider per URL, so the stack then imports it instead of creating a second |

- **The values are checked at synthesis**: a repository, branch or qualifier that is not a plain
  name, such as one holding `*`, stops it.
- **The region is not a setting**: it is `us-east-2` (D39).
