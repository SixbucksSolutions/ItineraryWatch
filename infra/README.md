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
- **It carries the `itinerarywatch-boundary` permissions boundary**, like every role the app makes
  (D47), and the boundary allows the same `sts:AssumeRole`.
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

## The execution policy and the boundary (D47)

**Two customer-managed IAM policies, kept in `policies/`, hold ItineraryWatch to its own services
and its own resources** in the account it shares with agentspace (D46). Terry creates both with
the AWS CLI before the bootstrap (step 4 below).

| Policy | Attached to | Holds |
|---|---|---|
| `itinerarywatch-cfn-exec` | The bootstrap's CloudFormation execution role, `cdk-itinwatch-cfn-exec-role-<account>-us-east-2`, through `cdk bootstrap --cloudformation-execution-policies`, in place of `AdministratorAccess` | What CloudFormation needs to create, change and delete ItineraryWatch's resources |
| `itinerarywatch-boundary` | Every IAM role the CDK app creates, as its permissions boundary | The most any of those roles MAY ever do |

- **The CDK app puts the boundary on every role.** `build()` in `app.py` sets CDK's own context
  key `@aws-cdk/core:permissionsBoundary` to `{"name": "itinerarywatch-boundary"}`, and each stack
  then adds the boundary to every `AWS::IAM::Role` in it: the roles CDK constructs make, raw
  `CfnRole`s, and the roles of custom-resource providers. It is set in code, not in `cdk.json`, so
  that it also holds in the tests and no `-c` flag can turn it off. `tests/test_stacks.py` checks
  every role in both stacks, with `githubOidcProviderExists` true and false, and a role added later.
- **The policies' names are in `itinerarywatch_infra/config.py`**, beside the other names, and the
  tests check the files against them.
- **Both policies name the `itinwatch` qualifier and `us-east-2`**, as the bootstrap does. A changed
  qualifier MUST be changed in both files too (see "For a self-hoster").
- **No account id is in either file (D3).** Every ARN's account field is `*`. **A policy variable
  MUST NOT be put in an ARN's account field**: IAM substitutes a variable in a `Resource` only in
  the resource part, after the ARN's fifth colon, and a test checks it. The policy variable
  `${aws:PrincipalAccount}`, which IAM replaces with the caller's account, is used where the
  account appears in a resource's name or in a condition: the assets bucket's name, the bootstrap
  roles' names in the boundary's `sts:AssumeRole`, and the boundary's ARN, which a `StringEquals`
  condition compares exactly.
- **A `*` account field reaches another account's resource only where that account's own resource
  policy grants it to one of these roles**, which no account does unless its owner chooses to. The
  identity policies CDK writes name this account's resources exactly, and the boundary only caps
  them.

### What the execution policy allows

| Statement | Allows | On |
|---|---|---|
| `BootstrapAssets` | Reading objects and listing the bucket, for the templates and the Lambda code | `cdk-itinwatch-assets-<account>-us-east-2` |
| `BootstrapVersion` | Reading the parameter each template's `CheckBootstrapVersion` rule reads | `/cdk-bootstrap/itinwatch/version` |
| `Functions` | Lambda's create, read, update, delete, version, alias, permission and tag actions; not invoking | Functions `itinerarywatch-*` |
| `Tables` | DynamoDB's table actions, including describing, tagging, backups, time to live and resource policies; not reading or writing items | Tables `itinerarywatch-*`, with their indexes and streams |
| `Apis` | API Gateway's `GET`, `POST`, `PUT`, `PATCH` and `DELETE` and REST API policies | REST and HTTP APIs, custom domain names and tags, in `us-east-2` |
| `Schedules` | EventBridge Scheduler's schedule and schedule-group actions and tags | Schedules named `itinerarywatch-*` in any group, every schedule in a group named `itinerarywatch-*`, and groups named `itinerarywatch-*` |
| `LogGroups` | Creating, deleting and tagging log groups, setting their retention, and reading their data protection policy | Log groups `itinerarywatch-*` and `/aws/lambda/itinerarywatch-*` |
| `Email` | SES's email identity actions, configuration sets and tags; not sending | Every identity in `us-east-2`, and configuration sets `itinerarywatch-*` |
| `Secrets` | Creating, describing, updating, deleting and tagging secrets and their resource policies; not reading a secret's value | Secrets `itinerarywatch-*` |
| `Certificates` | Describing, listing the tags of, and tagging ACM certificates | Every certificate in `us-east-2` |
| `OwnCertificates` | Deleting a certificate, removing its tags, or changing its options | Certificates in `us-east-2` tagged `project: itinerarywatch` |
| `UnscopedInRegion` | `acm:RequestCertificate`, `logs:DescribeLogGroups`, `logs:DescribeIndexPolicies`, `logs:DescribeResourcePolicies` and `secretsmanager:GetRandomPassword`, which take no resource ARN | `*`, in `us-east-2` only |
| `RolesWithBoundary` | Creating a role, putting, attaching, detaching or deleting its policies, and setting its boundary | Roles `itinerarywatch-*`, only when the role's boundary is `itinerarywatch-boundary` |
| `Roles` | Reading, tagging and updating a role, its trust policy and its description, and deleting it | Roles `itinerarywatch-*` |
| `PassRoles` | Passing a role to Lambda, EventBridge Scheduler or API Gateway, and no other service | Roles `itinerarywatch-*` |
| `OidcProvider` | Creating and reading GitHub's OIDC provider, and listing its tags | `oidc-provider/token.actions.githubusercontent.com` |
| `TagOidcProvider` | Tagging it, only with `project: itinerarywatch` | The same provider |
| `OwnOidcProvider` | Deleting it, removing its tags, or changing its thumbprints or client IDs | The same provider, only when it is tagged `project: itinerarywatch` |
| `DenyOtherBoundary` | **Denies** creating a role, or setting a role's boundary, with any boundary but `itinerarywatch-boundary`, or with none | Every role |
| `DenyBoundaryRemoval` | **Denies** removing any role's boundary | Every role |
| `DenyPolicyChanges` | **Denies** creating, deleting, versioning or tagging either policy | `itinerarywatch-boundary` and `itinerarywatch-cfn-exec` |

- **Nothing else is allowed**: no other service, no other region, no `iam:*`, no whole-service
  wildcard, and no IAM user, group or managed policy. A resource of a kind not listed, such as a
  queue, a bucket, a nested stack or a service-linked role, fails to deploy until the policy is
  widened (D47).
- **The deny statements hold even if another policy is ever attached to the execution role.**
  The boundary condition on `RolesWithBoundary` already stops a role being created without it; the
  denies make that, and the two policies, safe from a wider grant.
- **The resources CDK and CloudFormation name get the prefix from the stack.** A resource with no
  name set is named `<stack name>-<logical id>-<suffix>` by CloudFormation, so a role, a function, a
  table or a log group in `itinerarywatch-app` is named `itinerarywatch-app-...`. **A story that
  adds a secret, a schedule, a schedule group or an SES configuration set MUST give it an explicit
  name starting with `itinerarywatch-`**, because CloudFormation's generated names for those do not
  reliably start with the stack's name.
- **Three services' ARNs cannot carry an ItineraryWatch name, so they are held to `us-east-2`
  instead.** An API Gateway ARN holds the API's generated id, not its name; an ACM certificate's ARN
  holds a generated id; and an SES identity's ARN holds the instance's own domain or an address,
  which differs for each self-hosted instance (D3). Certificates are tagged `project:
  itinerarywatch`, so deleting or changing one needs that tag. Tag conditions were not used for API
  Gateway or SES: whether CloudFormation tags those when it creates them could not be checked
  without a deploy, which no agent MAY run (D45), and a wrong guess fails the first deploy.
- **A tag condition stops a mistake, not a determined template.** A template that first tags
  another project's certificate or OIDC provider `project: itinerarywatch` could then delete it.
  What stops that is that only this repository's `main` branch MAY deploy (D43).
- **No KMS permission is needed**: the bootstrap encrypts its assets bucket with the AWS-managed
  `aws/s3` key, whose key policy lets any principal in the account decrypt through S3. The
  bootstrap MUST NOT be given `--bootstrap-customer-key`, which would need one.
- **The policy is 5,983 of IAM's 6,144 characters** (white space is not counted), which a test
  checks. A widening that does not fit SHOULD go into a second policy, `itinerarywatch-cfn-exec-2`,
  given to `--cloudformation-execution-policies` beside the first, comma-separated, and added to
  `DenyPolicyChanges`.

### What the boundary allows

| Statement | Allows | On |
|---|---|---|
| `AssumeCdkBootstrapRoles` | `sts:AssumeRole`, for the GitHub deploy role | The bootstrap's roles, `cdk-itinwatch-*-role-<account>-us-east-2` |
| `InvokeFunctions` | `lambda:InvokeFunction` | Functions `itinerarywatch-*` |
| `TableData` | Reading and writing items, querying, scanning, describing the table and reading its stream | Tables `itinerarywatch-*`, with their indexes and streams |
| `WriteLogs` | Creating log groups and streams and writing log events | Log groups `itinerarywatch-*` and `/aws/lambda/itinerarywatch-*` |
| `SendEmail` | `ses:SendEmail` and `ses:SendRawEmail` | Every identity in `us-east-2`, and configuration sets `itinerarywatch-*` |
| `ReadSecrets` | Reading a secret's value and description | Secrets `itinerarywatch-*` |
| `ManageSchedules` | Creating, updating, deleting and reading schedules | Schedules named `itinerarywatch-*`, or in a group named `itinerarywatch-*` |
| `PassRolesToTheScheduler` | `iam:PassRole`, to EventBridge Scheduler only, so that a function MAY create a schedule | Roles `itinerarywatch-*` |

- **A role's permissions are what its own policies allow and the boundary also allows.** A CDK
  grant that is wider, such as the logs actions on `*` in `AWSLambdaBasicExecutionRole`, is cut down
  to the boundary.
- **The boundary holds no IAM write and no control-plane action.** Its one IAM action is passing an
  `itinerarywatch-*` role, which carries the boundary itself, to the scheduler.
- **The bootstrap's own roles do not carry it: `--custom-permissions-boundary` is not
  passed.** CDK's bootstrap puts that boundary on its CloudFormation execution role (and, with
  `--apply-permissions-boundary-to-all-roles`, on its other four), and this boundary holds none of
  the control-plane or IAM actions that role needs, so CloudFormation could then create nothing. The
  execution role is held in by its own policy and its deny statements instead.

## Pinned versions

**Every dependency MUST be pinned to an exact version.** The Python ones are in `pyproject.toml` and
`uv.lock`. The CDK CLI is an npm package run through `npx`, not installed in the repository,
so its version is written here and in `.github/workflows/infra.yml`; **the two MUST agree.**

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
  IAM policies, IAM roles, an OIDC provider, an S3 bucket, an ECR repository, an SSM parameter and
  CloudFormation stacks.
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
  `main` before step 6, so that every later deploy, Terry's and CI's, sees it.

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

### 4. Create the two policies

**This creates `itinerarywatch-boundary` and `itinerarywatch-cfn-exec` from the files in
`policies/`** (D47), each tagged `project: itinerarywatch`, and keeps their ARNs for step 5. Both
MUST exist before the bootstrap: the execution role is created with the one, and every role the
stacks create needs the other.

PowerShell:

```powershell
$BoundaryArn = aws iam create-policy --policy-name itinerarywatch-boundary --policy-document file://policies/itinerarywatch-boundary.json --tags "Key=project,Value=itinerarywatch" --query Policy.Arn --output text
$CfnExecArn = aws iam create-policy --policy-name itinerarywatch-cfn-exec --policy-document file://policies/itinerarywatch-cfn-exec.json --tags "Key=project,Value=itinerarywatch" --query Policy.Arn --output text
$BoundaryArn
$CfnExecArn
```

bash:

```bash
BOUNDARY_ARN=$(aws iam create-policy --policy-name itinerarywatch-boundary --policy-document file://policies/itinerarywatch-boundary.json --tags Key=project,Value=itinerarywatch --query Policy.Arn --output text)
CFN_EXEC_ARN=$(aws iam create-policy --policy-name itinerarywatch-cfn-exec --policy-document file://policies/itinerarywatch-cfn-exec.json --tags Key=project,Value=itinerarywatch --query Policy.Arn --output text)
echo "$BOUNDARY_ARN"
echo "$CFN_EXEC_ARN"
```

- **The last two lines print the two ARNs**, `arn:aws:iam::<account>:policy/<name>`. An empty line
  means that `create-policy` failed, and the bootstrap MUST NOT go on until both are printed.
- **If a policy already exists** (`EntityAlreadyExists`), as on a second run, its ARN is fixed by
  its name, and the variable MUST be set to it by hand: in PowerShell,
  `$CfnExecArn = "arn:aws:iam::${AccountId}:policy/itinerarywatch-cfn-exec"`, and in bash,
  `CFN_EXEC_ARN="arn:aws:iam::${ACCOUNT_ID}:policy/itinerarywatch-cfn-exec"`. If its document
  differs from the file, it MUST be updated as "Changing a policy later" says.

### 5. Bootstrap the account and region

**This creates the `CDKToolkit-itinwatch` stack in `us-east-2`**, with ItineraryWatch's own
qualifier `itinwatch` (D46): an S3 bucket for assets (`cdk-itinwatch-assets-<account>-us-east-2`),
an ECR repository for images, the SSM parameter `/cdk-bootstrap/itinwatch/version` holding the
bootstrap's version, and five IAM roles (`cdk-itinwatch-deploy-role-...`,
`cdk-itinwatch-file-publishing-role-...`, `cdk-itinwatch-image-publishing-role-...`,
`cdk-itinwatch-lookup-role-...` and `cdk-itinwatch-cfn-exec-role-...`), each tagged
`project: itinerarywatch`.

- **`--cloudformation-execution-policies` MUST be given the ARN from step 4**, so that the
  CloudFormation execution role (`cdk-itinwatch-cfn-exec-role-...`) holds `itinerarywatch-cfn-exec`
  and not `AdministratorAccess` (D47). The CDK CLI prints `Execution policies:` and the ARN; if it
  instead warns that it is using the default execution policy `AdministratorAccess`, the ARN was
  empty, and the bootstrap MUST be run again with it. CloudFormation uses that role to create the
  stacks' resources, and only the bootstrap's deploy role can pass it.
- **`--custom-permissions-boundary` MUST NOT be given**: the bootstrap would put the boundary on its
  execution role, which could then create nothing (see "What the boundary allows").
- **The bootstrap's roles trust the whole account**, as `cdk bootstrap` makes them, so any IAM
  principal in the shared account that is allowed `sts:AssumeRole` on them can use them. From
  GitHub, only the role from step 6 can.
- **The qualifier and the toolkit stack name MUST be given exactly as below.** `cdk.json` sets the
  same two, and the stacks look for the bootstrap under them.

PowerShell:

```powershell
npx --yes aws-cdk@2.1149.0 bootstrap "aws://$AccountId/us-east-2" --qualifier itinwatch --toolkit-stack-name CDKToolkit-itinwatch --cloudformation-execution-policies $CfnExecArn --tags project=itinerarywatch
```

bash:

```bash
npx --yes aws-cdk@2.1149.0 bootstrap "aws://${ACCOUNT_ID}/us-east-2" --qualifier itinwatch --toolkit-stack-name CDKToolkit-itinwatch --cloudformation-execution-policies "$CFN_EXEC_ARN" --tags project=itinerarywatch
```

### 6. Deploy the deploy-role stack

**This creates GitHub's OIDC provider (unless step 2 found one) and the role**, with the
`itinerarywatch-boundary` boundary, through the execution role and its scoped policy. The CDK CLI
shows the IAM changes and asks for approval; Terry reads them, then answers `y`. The stack's output
`DeployRoleArn` is the role's ARN. **An `AccessDenied` here names the action and resource the
execution policy lacks**, and the policy is then widened as "Changing a policy later" says.

PowerShell and bash:

```bash
npx --yes aws-cdk@2.1149.0 deploy itinerarywatch-deploy-role
```

### 7. Read the role ARN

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

### 8. Set the two repository variables

**They MUST be GitHub Actions variables, not secrets**: neither is a secret, and a variable stays
readable in the workflow logs that need it. The deploy workflow (E0.2-T03-S03) reads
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

## Changing a policy later

**A later epic that adds a service MUST widen the execution policy and the boundary in the same
change (D47)**, in `policies/`, with its tests. **Terry applies the new version himself, from his
laptop**, as in the bootstrap: no agent MAY (D43, D45). The ARNs do not change, so the bootstrap
does not need running again.

PowerShell, from `infra/`, with `$AccountId` set as in step 1:

```powershell
aws iam list-policy-versions --policy-arn "arn:aws:iam::${AccountId}:policy/itinerarywatch-cfn-exec" --query "Versions[].[VersionId,IsDefaultVersion]" --output text
aws iam create-policy-version --policy-arn "arn:aws:iam::${AccountId}:policy/itinerarywatch-cfn-exec" --policy-document file://policies/itinerarywatch-cfn-exec.json --set-as-default
```

bash, from `infra/`, with `ACCOUNT_ID` set as in step 1:

```bash
aws iam list-policy-versions --policy-arn "arn:aws:iam::${ACCOUNT_ID}:policy/itinerarywatch-cfn-exec" --query "Versions[].[VersionId,IsDefaultVersion]" --output text
aws iam create-policy-version --policy-arn "arn:aws:iam::${ACCOUNT_ID}:policy/itinerarywatch-cfn-exec" --policy-document file://policies/itinerarywatch-cfn-exec.json --set-as-default
```

- **The boundary is updated the same way**, with `itinerarywatch-boundary` in place of
  `itinerarywatch-cfn-exec` in both the ARN and the file name.
- **A boundary that is widened MUST be applied before the deploy that needs it**, and one that is
  narrowed only after the deploy that stops needing it, so that no running role loses a permission
  it still uses.
- **IAM keeps at most five versions of a policy.** When `list-policy-versions` shows five, the
  oldest version that is not the default MUST be deleted first, with
  `aws iam delete-policy-version --policy-arn <the same ARN> --version-id <its id, such as v1>`.
- **The new version takes effect at once**, for every role that holds the policy. An earlier one
  MAY be restored with `aws iam set-default-policy-version --policy-arn <the same ARN> --version-id
  <its id>`.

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
  deploy sees it; `cdk bootstrap` MUST then be given the same one, and **every `itinwatch` in both
  files in `policies/` MUST be changed to it** before step 4, since the policies name the
  bootstrap's bucket, parameter and roles.
- **The region is not a setting**: it is `us-east-2` (D39).
