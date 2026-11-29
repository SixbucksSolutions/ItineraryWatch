# ItineraryWatch infrastructure

RFC 2119 keywords; the capitals are load-bearing.

This is ItineraryWatch's AWS infrastructure, defined with the AWS CDK in Python (D38). Every
resource MUST be in `us-east-2` (D39), and `us-east-1` MUST NOT be used. Terry's instance is
deployed into the Sixbucks Solutions AWS account, which agentspace shares (D46).

## What is here

| Stack | Holds |
|---|---|
| `itinerarywatch-app` | The application. It is empty for now; later stories add the Rust Lambda functions, the table and the scheduler (D34, D37) |
| `itinerarywatch-deploy-role` | GitHub's OIDC provider for `token.actions.githubusercontent.com`, and the role `itinerarywatch-github-deploy`, which only this repository's `main` branch MAY assume |

- **The role's trust policy** has one statement: it accepts `sts:AssumeRoleWithWebIdentity` from
  GitHub's OIDC provider only when the token's `aud` is `sts.amazonaws.com` and its `sub` is exactly
  `repo:SixbucksSolutions/ItineraryWatch:ref:refs/heads/main`, both compared with `StringEquals`. No
  wildcard is used.
- **So the deploy job MUST NOT name a GitHub environment** (`environment:`): a job that does gets
  the `sub` `repo:<owner>/<name>:environment:<name>`, which the trust policy refuses.
- **The role's one permission** is `sts:AssumeRole` on the four roles `cdk bootstrap` creates for
  the `itinwatch` qualifier in this account and region:
  `cdk-itinwatch-{deploy,file-publishing,image-publishing,lookup}-role-<account>-us-east-2`. The
  bootstrap's own roles hold the permissions to change resources, so this role holds none.
- **Its sessions last one hour** at most.
- **The bootstrap is ItineraryWatch's own (D46)**: the qualifier `itinwatch` and the toolkit stack
  `CDKToolkit-itinwatch`, so that its roles and assets bucket never mix with agentspace's or
  anything else in the account. `cdk.json` sets both, so `cdk deploy` and `cdk synth` need no flag
  for them.
- **Every resource carries the tag `project: itinerarywatch`**, and every name the app sets starts
  with `itinerarywatch` (D46).
- **The account comes from the environment**: the CDK CLI reads it from the caller's credentials at
  deploy time. Nothing of Terry's account is in the repository.
- **No secret MAY be kept in SSM Parameter Store**, which the agentspace host's instance role can
  read across the account (D45, D46). A secret ItineraryWatch needs later MUST be kept in AWS
  Secrets Manager.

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
| Python | 3.14 | `.python-version`; `uv` downloads it when it is missing |
| Node.js | The version in the repository's `.nvmrc` | `.nvmrc` |
| `uv` | 0.13.10 | `.github/workflows/infra.yml` |
| `ruff`, `mypy`, `pytest` | 0.17.6, 2.4.1, 9.2.0 | `pyproject.toml`, `uv.lock` |

## Run the checks

**Run these from `infra/`.** CI runs the same on each pull request (`.github/workflows/infra.yml`),
and a finding MUST fail it (D30).

**On an agent's machine they MUST run with `AWS_EC2_METADATA_DISABLED=true` and with no AWS
credential in the environment (D45)**, so that the CDK app, its tests and the CDK CLI cannot reach
the host's instance role or anything else, and fail closed. None of them needs AWS: `cdk synth`
makes no AWS call and needs no credential.

bash:

```bash
NO_AWS="env -u AWS_ACCESS_KEY_ID -u AWS_SECRET_ACCESS_KEY -u AWS_SESSION_TOKEN -u AWS_PROFILE AWS_EC2_METADATA_DISABLED=true"
$NO_AWS uv sync --locked
$NO_AWS uv run ruff check
$NO_AWS uv run ruff format --check
$NO_AWS uv run mypy --strict
$NO_AWS uv run pytest
$NO_AWS npx --yes aws-cdk@2.1149.0 synth
```

PowerShell:

```powershell
$env:AWS_EC2_METADATA_DISABLED = "true"
Remove-Item Env:AWS_ACCESS_KEY_ID, Env:AWS_SECRET_ACCESS_KEY, Env:AWS_SESSION_TOKEN, Env:AWS_PROFILE -ErrorAction SilentlyContinue
uv sync --locked
uv run ruff check
uv run ruff format --check
uv run mypy --strict
uv run pytest
npx --yes aws-cdk@2.1149.0 synth
Remove-Item Env:AWS_EC2_METADATA_DISABLED
```

- **An agent MUST NOT run `cdk bootstrap`, `cdk deploy`, `cdk diff` or `cdk destroy`**, and no AWS
  credential MAY be used on the agent host: not Terry's, and not the host's own role (D43, D45).
- **`ruff` runs with its full rule set**, and each rule turned off is listed in `pyproject.toml` with
  its reason (D30).

## The one-time bootstrap, run by Terry from his laptop

**Terry MUST run this himself, from his laptop with his own AWS CLI** (D43). It MUST NOT be run on
the agent host. After it, every deploy goes through GitHub's OIDC to the role below (D44), and no
AWS key is stored anywhere.

**These steps use Terry's own credentials, so they MUST NOT carry `AWS_EC2_METADATA_DISABLED`**:
run them in a new PowerShell window, not one where the checks above set it. **Every step MUST run
in that one window**, because later steps use the variables earlier ones set.

**Needs, on the laptop:**

- **The AWS CLI**, configured for the Sixbucks Solutions account (D46) with permission to create
  IAM roles, an OIDC provider, an S3 bucket, an ECR repository, an SSM parameter and CloudFormation
  stacks.
- **Node.js** at the version in the repository's `.nvmrc`, for `npx` and the CDK CLI.
- **`uv`**, which installs Python 3.14 and the pinned packages for the CDK app.
- **The `gh` CLI**, signed in to GitHub as a user who can change the repository's settings.
- **A clone of this repository**, on an up-to-date `main`.

### 1. Check the identity

**Check that the account is the Sixbucks Solutions one before anything is created.**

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

### 2. Check for GitHub's OIDC provider

**An account holds one OIDC provider per URL, and agentspace shares this account (D46)**, so
GitHub's provider MAY already be there.

PowerShell and bash:

```bash
aws iam list-open-id-connect-providers --query "OpenIDConnectProviderList[].Arn" --output text
```

- **If no ARN ending in `oidc-provider/token.actions.githubusercontent.com` is listed**, go on to
  step 3; the deploy-role stack creates the provider.
- **If one is listed**, the stack MUST use it instead of creating a second, or its deploy fails.
  Check that its client IDs include `sts.amazonaws.com` (the command below prints them), then set
  `"githubOidcProviderExists": true` in the `context` block of `infra/cdk.json` and merge that to
  `main` before step 5, so that every later deploy, Terry's and CI's, sees it.

PowerShell:

```powershell
aws iam get-open-id-connect-provider --open-id-connect-provider-arn "arn:aws:iam::${AccountId}:oidc-provider/token.actions.githubusercontent.com" --query ClientIDList
```

bash:

```bash
aws iam get-open-id-connect-provider --open-id-connect-provider-arn "arn:aws:iam::${ACCOUNT_ID}:oidc-provider/token.actions.githubusercontent.com" --query ClientIDList
```

### 3. Install the dependencies

**Run this from the repository's root.** Every later step runs from `infra/`.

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

### 4. Bootstrap the account and region

**This creates the `CDKToolkit-itinwatch` stack in `us-east-2`**, with ItineraryWatch's own
qualifier `itinwatch` (D46): an S3 bucket for assets (`cdk-itinwatch-assets-<account>-us-east-2`),
an ECR repository for images, the SSM parameter `/cdk-bootstrap/itinwatch/version` holding the
bootstrap's version, and five IAM roles (`cdk-itinwatch-deploy-role-...`,
`cdk-itinwatch-file-publishing-role-...`, `cdk-itinwatch-image-publishing-role-...`,
`cdk-itinwatch-lookup-role-...` and `cdk-itinwatch-cfn-exec-role-...`), each tagged
`project: itinerarywatch`.

- **With no `--cloudformation-execution-policies`, the bootstrap gives its CloudFormation execution
  role (`cdk-itinwatch-cfn-exec-role-...`) `AdministratorAccess`**, and the CDK CLI warns that it
  is using that default. CloudFormation uses that role to create the stacks' resources, and only
  the bootstrap's deploy role can pass it.
- **The bootstrap's roles trust the whole account**, as `cdk bootstrap` makes them, so any IAM
  principal in the shared account that is allowed `sts:AssumeRole` on them can use them. From
  GitHub, only the role from step 5 can.
- **The qualifier and the toolkit stack name MUST be given exactly as below.** `cdk.json` sets the
  same two, and the stacks look for the bootstrap under them.

PowerShell:

```powershell
npx --yes aws-cdk@2.1149.0 bootstrap "aws://$AccountId/us-east-2" --qualifier itinwatch --toolkit-stack-name CDKToolkit-itinwatch --tags project=itinerarywatch
```

bash:

```bash
npx --yes aws-cdk@2.1149.0 bootstrap "aws://${ACCOUNT_ID}/us-east-2" --qualifier itinwatch --toolkit-stack-name CDKToolkit-itinwatch --tags project=itinerarywatch
```

### 5. Deploy the deploy-role stack

**This creates GitHub's OIDC provider (unless step 2 found one) and the role.** The CDK CLI shows
the IAM changes and asks for approval; Terry reads them, then answers `y`. The stack's output
`DeployRoleArn` is the role's ARN.

PowerShell and bash:

```bash
npx --yes aws-cdk@2.1149.0 deploy itinerarywatch-deploy-role
```

### 6. Read the role ARN

PowerShell:

```powershell
$RoleArn = aws cloudformation describe-stacks --stack-name itinerarywatch-deploy-role --region us-east-2 --query "Stacks[0].Outputs[?OutputKey=='DeployRoleArn'].OutputValue" --output text
$RoleArn
```

bash:

```bash
ROLE_ARN=$(aws cloudformation describe-stacks --stack-name itinerarywatch-deploy-role --region us-east-2 --query "Stacks[0].Outputs[?OutputKey=='DeployRoleArn'].OutputValue" --output text)
echo "$ROLE_ARN"
```

### 7. Set the two repository variables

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

**A self-hosted instance (D3) needs an AWS account and runs the same steps.** What changes is CDK
context, set in the `context` block of `cdk.json` or with `-c key=value` on the command line:

| Context key | Default | Change it to |
|---|---|---|
| `githubRepository` | `SixbucksSolutions/ItineraryWatch` | The `owner/name` of the self-hoster's repository |
| `githubBranch` | `main` | The one branch allowed to deploy |
| `@aws-cdk/core:bootstrapQualifier` | `itinwatch` | The qualifier given to `cdk bootstrap --qualifier`, if it was another one |
| `githubOidcProviderExists` | `false` | `true` if the account already has GitHub's OIDC provider: an account holds one provider per URL, so the stack then uses it instead of creating a second |

- **The values are checked at synthesis**: a repository, branch or qualifier that is not a plain
  name, such as one holding `*`, stops it, and so does a `githubOidcProviderExists` that is not
  `true` or `false`.
- **`githubOidcProviderExists` MUST NOT be changed after the deploy-role stack is first deployed**:
  turning it on would delete the provider the stack created, and turning it off would try to create
  a second one.
- **A changed qualifier MUST be set in `cdk.json`**, beside `"toolkitStackName"`, so that every
  deploy sees it; `cdk bootstrap` MUST then be given the same one.
- **The region is not a setting**: it is `us-east-2` (D39).
