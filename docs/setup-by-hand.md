# Setting up an instance by hand

RFC 2119 keywords; the capitals are load-bearing.

**This is the step-by-step guide that v0.9 proved, and it stays** (D161, D216, D231): it goes only
when both of D170's time targets are met (D218), and the setup's, under 30 minutes, was missed in
both walks, E0.10-T04's and E0.11-T02's
([docs/runs/v0.11-loose-ends.md](runs/v0.11-loose-ends.md)). **[`docs/setup.md`](setup.md) is the
guide**: it sets an instance up with `uv run itinerarywatch setup`. Where this file says "this
guide", it means itself, and its section numbers are its own.

**This guide sets up a new ItineraryWatch instance from nothing**: fresh AWS, Cloudflare, Clerk
and GitHub accounts and a domain, through the first deploy, the first sign-in, a first watch and
its first scheduled check, and then tears it all down (D3, D147 7). Each step is a command or a
click, with what to expect. **Its sections MUST be followed in order**: each one uses what the
ones before it made.

- **`example.com` stands for the instance's domain throughout**, `api.example.com` for its API's
  domain, and `example-owner/ItineraryWatch` for its fork. Put the instance's own in their place.
- **Every command runs on your own computer, with your own credentials**, never on a shared or
  agent machine (D43, D45). Commands are given for PowerShell and for bash; where one block is
  marked "PowerShell and bash", it runs unchanged in both.
- **Nothing this guide prints or makes MAY be committed, or pasted into an issue, a pull request or
  a message**: account ids, ARNs, tokens, keys you were not told are public, and email addresses
  (D92). The fork is public, so its commits and its Actions logs are too.
- **An instance holds its own values in one JSON object** (D147 6), kept in a file on your computer
  and in the fork's repository variable `ITINERARYWATCH_INSTANCE`. Section 3 explains every key.
- **[`infra/README.md`](../infra/README.md) says why each piece is built as it is**; this guide
  says only how to set it up.

## 1. The accounts, and what they cost

### 1.1 The tools on your computer

**These MUST be installed before section 2:**

- **The AWS CLI**, version 2.
- **Node.js** at the version in the repository's `.nvmrc`, for `npx` and the CDK CLI.
- **`uv`**, which installs the pinned Python and the CDK app's packages.
- **`git`**, and **the `gh` CLI**, signed in (`gh auth login`) to the GitHub account that will own
  the fork.
- **`jq`**, for bash only, to read the instance's values.

### 1.2 AWS: a member account of its own

**The instance MUST have an AWS account of its own**: every resource it makes is named with the
fixed prefix `itinerarywatch`, which the scoped policies name (D47, D147 6), so one account holds
at most one instance.

1. **In the AWS Organizations console of your organization's management account**: AWS accounts,
   then Add an AWS account, then Create an AWS account. Give it a name and an email address for
   its root user that no other AWS account uses, then Create AWS account. **Expect** the new
   account to be listed as Active within a few minutes.
2. **Sign in to the new account with an identity that holds administrator rights in it**, such as
   through IAM Identity Center or the `OrganizationAccountAccessRole` that Organizations makes in
   it, and **configure the AWS CLI for it**, such as a named profile set as `AWS_PROFILE`. For the
   role, with the new account's id from the console's list, your management account's existing
   profile, and the region you will choose as `awsRegion` (section 3.2).

   **The profile's name MUST be one that no profile on your computer already has**, such as
   `itinerarywatch-demo`: `aws configure set` changes a profile that exists without asking, so
   reusing the name of another instance's profile would point that instance's commands at the new
   account. **List the names already in use first**, PowerShell and bash:

   ```bash
   aws configure list-profiles
   ```

   **`<management profile>` is a profile already on your computer whose credentials are in your
   organization's management account**: the CLI uses them to assume the new account's
   `OrganizationAccountAccessRole`. To find it, run `aws sts get-caller-identity --profile <name>
   --query Account --output text` for a listed name, and compare the id with the account the
   Organizations console marks "management account". If none matches, configure one first, such
   as with `aws configure sso` or an access key of an administrator in that account.

   Then, with the new name in place of `<profile>`, PowerShell and bash:

   ```bash
   aws configure set role_arn arn:aws:iam::<new account id>:role/OrganizationAccountAccessRole --profile <profile>
   aws configure set source_profile <management profile> --profile <profile>
   aws configure set region <region> --profile <profile>
   ```

   **Then set `AWS_PROFILE` to that name in every window this guide uses**, before any AWS
   command: `$env:AWS_PROFILE = "<profile>"` in PowerShell, `export AWS_PROFILE=<profile>` in
   bash.
3. **Check it**, PowerShell and bash:

   ```bash
   aws sts get-caller-identity --query Account --output text
   ```

   **Expect** the new account's 12-digit id. **Every AWS command in this guide MUST run as that
   account**; if it prints another, fix the CLI's configuration before going on.
4. **Check the account's Lambda concurrency, and ask for more now if it is low.** The stack reserves
   concurrency for four of its functions, 8 in all (`infra/itinerarywatch_infra/app_stack.py`'s
   `*_RESERVED_CONCURRENCY`), and Lambda refuses a reservation that would leave less than 100
   unreserved, so **an account whose limit is below 108 fails the first deploy**. A new account's
   limit MAY be as low as 10, and a raise MAY take hours, so it is asked for here, long before
   section 8. PowerShell and bash, with the region you will choose as `awsRegion`:

   ```bash
   aws lambda get-account-settings --region <region> --query AccountLimit.ConcurrentExecutions
   ```

   **Expect a number of at least 108**, such as `1000`, or `400` as the member account this guide
   was proved with had (E0.9-T05-S01). If it prints less, ask for 1,000, PowerShell and bash:

   ```bash
   aws service-quotas request-service-quota-increase --service-code lambda --quota-code L-B99A9384 --desired-value 1000 --region <region>
   ```

   **Section 8 MUST NOT start until the first command prints at least 108.** Run it again from
   time to time while you work through sections 2 to 7.

**A standalone AWS account MAY be used instead of a member account**, set up the same way. A
member account is what this guide was proved with (D147 7), and it is closed in the teardown.

### 1.3 Cloudflare: an account and the domain

**Each instance in a Cloudflare account MUST have a Worker name of its own.** The web app's Worker
is named by the instance's optional `webWorkerName` (D169), and `itinerarywatch-web` when the key
is absent (`web/wrangler.jsonc`), so a second instance with the same name, in the same account,
would have its deploy replace the first one's web app, and section 9.9's teardown would delete it.
**One Cloudflare account MAY hold more than one instance**, each with its own `webWorkerName` in
its values (step 2.1). An account that holds other zones and Workers MAY be used, as long as none
of its Workers has the instance's Worker name. **v0.10's setup command, once it exists, MUST refuse
to deploy over a Worker of the instance's name that is not its own** (D169). **Until then, before
the first deploy, the owner MUST look in Workers & Pages for a Worker of that name, and MUST choose
another `webWorkerName` if one is there.**

1. **Make a Cloudflare account** at <https://dash.cloudflare.com/sign-up>, on its Free plan.
2. **Register a domain with Cloudflare Registrar**: Domain Registration, then Register Domains,
   then search for a name and purchase it. **Expect** the domain to appear under Websites, as an
   active zone on Cloudflare's nameservers, which makes section 4's DNS work with no transfer.
3. **A domain registered elsewhere MAY be used**, as E0.9-T05-S01's was: only its DNS moves to the
   Cloudflare account, and its registration stays where it is (a new domain cannot be transferred
   for 60 days anyway). Add a domain, with the domain's name; **when Cloudflare offers to scan for
   existing records, an imported `A`, `AAAA` or `CNAME` at the apex MUST be deleted** (section
   4.1); then the Free plan. At its registrar, **turn DNSSEC off if it is on**, and change its
   nameservers to the two Cloudflare names shown. Wait until the zone shows Active, usually within
   minutes and at most a day; the zone's Overview offers to check the nameservers again.
4. **A zone already in another Cloudflare account MUST be moved to the instance's account**, as in
   E0.9-T05-S01: the web app's Worker can take as its custom domain only a zone in its own
   account (Cloudflare's Custom Domains page: a Custom Domain cannot be created "on a zone you do
   not own"). Add the domain in the instance's account as step 3
   does, and change the nameservers at the registrar to the pair this account shows, which MAY
   differ from the other account's. Once it is Active here, the other account's copy shows as
   moved, and **SHOULD be deleted there at once**: while both exist, a record added in the wrong
   account is silently not served, as happened in E0.9-T05-S01. **Check the account's name at the
   top of the dashboard before adding any record.**

### 1.4 Clerk: an account

**Make a Clerk account** at <https://dashboard.clerk.com/sign-up>. The application itself is made in
section 5, once the domain's DNS is on Cloudflare. **This guide is proved on Clerk's free plan,
Hobby** (D147 7); section 1.6 says what it holds.

### 1.5 GitHub: an account and the fork

1. **Fork the upstream repository, `SixbucksSolutions/ItineraryWatch`**, into the account or
   organization that will own the instance, and clone it, PowerShell and bash. **Run these commands
   from a folder that holds no folder named `ItineraryWatch`**, since the clone makes one there:

   ```bash
   gh repo fork SixbucksSolutions/ItineraryWatch --clone
   ```

   **Expect** a new public repository, `<owner>/ItineraryWatch`, and a clone of it in a folder named
   `ItineraryWatch`. Add `--org <organization>` to fork into an organization. The upstream
   repository is public, so its fork is too. **The fork's `<owner>/<name>` is its
   `githubRepository`** (section 3).

   **`gh` ends with a line saying that `SixbucksSolutions/ItineraryWatch`, the upstream, is set as
   the clone's default repository**, so a `gh` command run in the clone without `--repo` acts on
   the upstream. **Make the fork the default at once**, from the clone, PowerShell and bash:

   ```bash
   cd ItineraryWatch
   gh repo set-default example-owner/ItineraryWatch
   ```

   **Expect** `gh` to say the fork is set as the default repository. Every `gh` command in this
   guide still names the fork with `--repo`, which MUST NOT be left out.
2. **Switch the fork's Actions on**: on the fork's page, Actions, then "I understand my workflows,
   go ahead and enable them". GitHub turns a fork's workflows off until this is clicked, and the
   deploy is one of them. **The Actions tab MAY then still list no workflow**, since nothing has
   run yet. Check from the clone, PowerShell and bash:

   ```bash
   gh workflow list --all --repo example-owner/ItineraryWatch
   ```

   **Expect nine workflows, each `active`**: Check run, Deploy, History show, Infra, Markdown,
   Rehearsal run, Rust, Summary run and Web.
3. **Read the fork's two numeric ids**, which the deploy role's trust policy names (D50).
   PowerShell and bash, with the fork's `owner/name`:

   ```bash
   gh api repos/example-owner/ItineraryWatch --jq '.full_name, .owner.id, .id'
   ```

   **Expect** three lines: the fork's `owner/name`, which is `githubRepository` **exactly as
   printed, in the same case**; then two numbers, `githubOwnerId` and `githubRepositoryId`. They
   are public, not secrets. **The deploy role's trust compares the subject case for case**, so a
   `githubRepository` whose case differs from GitHub's makes the role refuse every deploy.

### 1.6 What each account costs

**AWS's figures are estimates**: the repository records no measured bill for an instance. An
instance used by a family checks a few searches a day and serves a handful of visits a month
(D83), and its AWS cost is expected to stay within cents a month, much of it inside the free tiers
while other use leaves room in them; a member account shares its organization's free tiers.

| Account | Plan | What it costs | Source |
| --- | --- | --- | --- |
| AWS | Pay as you go | An estimate of well under $1 a month at a family's use. The API function's warming ping is about $0.02 a month before the free tiers. Lambda is $0.20 a million requests, its free tier 1 million requests and 400,000 GB-seconds a month; EventBridge Scheduler $1.00 a million invocations, the first 14 million a month free; HTTP APIs $1.00 a million requests; DynamoDB on demand about $0.25 a GB-month stored, 25 GB free, and point-in-time recovery about $0.20 a GB-month; SES $0.10 a thousand emails; ACM's public certificate no charge; SQS, for the checks queue, 1 million requests a month free; CloudWatch Logs, for the functions' logs, 5 GB a month free, then about $0.50 a GB ingested; S3, for the bootstrap's bucket of each deploy's templates and function code, by the GB-month stored | [`docs/research/cold-start.md`](research/cold-start.md); <https://aws.amazon.com/lambda/pricing/>, <https://aws.amazon.com/eventbridge/pricing/>, <https://aws.amazon.com/api-gateway/pricing/>, <https://aws.amazon.com/dynamodb/pricing/on-demand/> (whose examples are priced for US East (N. Virginia)), <https://aws.amazon.com/ses/pricing/>, <https://aws.amazon.com/certificate-manager/pricing/>, <https://aws.amazon.com/sqs/pricing/>, <https://aws.amazon.com/cloudwatch/pricing/> (whose examples are priced for US East), <https://aws.amazon.com/s3/pricing/> |
| Cloudflare | Free | $0 a month for the zone and its DNS. The web app is a Worker with static assets only, and requests to static assets are free and unlimited | <https://www.cloudflare.com/plans/network-cdn/>, <https://developers.cloudflare.com/workers/platform/pricing/> |
| The domain | Cloudflare Registrar, at cost | About $10 a year (D147 7); Cloudflare's registrations start at $7.85, and the price depends on the top-level domain | <https://www.cloudflare.com/plans/network-cdn/> |
| Clerk | Hobby | $0, with up to 50,000 monthly retained users an application, a custom domain and custom session tokens, and "Secured by Clerk" branding on Clerk's pages. Pro is $25 a month, or $20 a month billed annually; one instance ran on a paid plan at $240 a year (D114) | <https://clerk.com/pricing> |
| GitHub | Free | $0; Actions minutes are free for public repositories, as the fork is | <https://github.com/pricing> |
| Google Cloud | Optional | Only for Google sign-in (section 5.3); this guide does not price it | |
| Your time | | About 2 to 3 hours, over a sitting or two (D147 7), with waits for DNS and for the next day's scheduled check | |

**Prices are the providers' as read on 2026-12-07, and change**; the pages above are the source.

## 2. The AWS bootstrap with the scoped policies

**This makes, in the new account and the instance's region**: the three scoped IAM policies
(D47, D147 8), CDK's bootstrap with the instance's own qualifier, and the deploy-role stack, whose
role is the only one GitHub's deploy MAY assume (D43). **It MUST be run by you, from your own
computer, once**; every deploy after it goes through GitHub's OIDC, with no AWS key stored
anywhere (D44).

**Every step of this section MUST run in one terminal window**, since later steps use the variables
earlier ones set, **from the clone of the fork, on an up-to-date `main`**. Run nothing from it with
`AWS_EC2_METADATA_DISABLED` set: these commands use your own credentials.

### 2.1 Start the instance's values file

**Copy `instance.example.json` to a file outside the clone**, `itinerarywatch-instance.json` in your
home folder, so that it can never be committed. **The copy replaces a file of that name without
asking**: if another instance's values are kept there, choose another name, and use it wherever
this guide names the file. Check first, PowerShell: `Test-Path "$HOME\itinerarywatch-instance.json"`,
which MUST print `False`; bash: `ls "$HOME/itinerarywatch-instance.json"`, which MUST say there is
no such file. Then, PowerShell, from the clone's root:

```powershell
Copy-Item instance.example.json "$HOME\itinerarywatch-instance.json"
```

Bash, from the clone's root:

```bash
cp instance.example.json "$HOME/itinerarywatch-instance.json"
```

**Then edit it now**, in any text editor, as section 3.2's table says, for every key but these, which
later sections fill:

- **The four Clerk keys** keep the example's values until section 5.
- **`cloudflareZoneId`** keeps the example's value until section 4.
- **`apiCertificateId` MUST be `null`** until section 7: the example's id names no certificate.
- **`webWorkerName` is not in the example, and MUST be added when the Cloudflare account already
  holds a Worker named `itinerarywatch-web`** (section 1.3), as
  `"webWorkerName": "<a name of its own>"`: 1 to 63 lowercase letters, digits and hyphens, not
  starting or ending with a hyphen (`infra/README.md`, "The instance's values"). Absent, the Worker
  is `itinerarywatch-web`.

**The three GitHub keys SHOULD be written by command, not typed**: the deploy role trusts the
subject they make case for case, and a `githubRepository` typed in another case than GitHub's made
the first deploy of E0.9-T05-S01 fail with `Not authorized to perform
sts:AssumeRoleWithWebIdentity`. Once the file is saved, from the clone's root, with the fork's
`owner/name` in place of `example-owner/ItineraryWatch`, PowerShell:

```powershell
$Fork = gh api repos/example-owner/ItineraryWatch | ConvertFrom-Json
$Values = Get-Content -Raw "$HOME\itinerarywatch-instance.json" | ConvertFrom-Json
$Values.githubRepository = $Fork.full_name
$Values.githubOwnerId = "$($Fork.owner.id)"
$Values.githubRepositoryId = "$($Fork.id)"
$Values | ConvertTo-Json | Set-Content -Encoding ascii "$HOME\itinerarywatch-instance.json"
```

Bash:

```bash
FORK="$(gh api repos/example-owner/ItineraryWatch)"
jq --arg name "$(jq -r .full_name <<<"$FORK")" --arg owner "$(jq -r .owner.id <<<"$FORK")" --arg id "$(jq -r .id <<<"$FORK")" '.githubRepository = $name | .githubOwnerId = $owner | .githubRepositoryId = $id' "$HOME/itinerarywatch-instance.json" > "$HOME/itinerarywatch-instance.json.new"
mv "$HOME/itinerarywatch-instance.json.new" "$HOME/itinerarywatch-instance.json"
```

**The example's values pass every check**, so the bootstrap runs while those keys are not yet the
instance's; the deploy-role stack reads only the region, the qualifier and the GitHub keys. **The
first deploy, in section 8, MUST NOT start until every key holds the instance's own value.**

### 2.2 Check the identity and read the instance's values

**This checks that the account is the new one before anything is made**, then reads the values
into `ITINERARYWATCH_INSTANCE`, which the CDK app reads, and keeps the account, region, qualifier
and repository for the later steps. **Run it from the clone's root.** **Any later section that runs
AWS commands in a new window MUST run this step again first.**

PowerShell:

```powershell
aws sts get-caller-identity
$AccountId = aws sts get-caller-identity --query Account --output text
$env:ITINERARYWATCH_INSTANCE = Get-Content -Raw "$HOME\itinerarywatch-instance.json"
$Instance = $env:ITINERARYWATCH_INSTANCE | ConvertFrom-Json
$Region = $Instance.awsRegion
$Qualifier = $Instance.bootstrapQualifier
$Repository = $Instance.githubRepository
$env:AWS_REGION = $Region
$AWS_REGION = $Region
"$Region $Qualifier $Repository"
```

Bash:

```bash
aws sts get-caller-identity
ACCOUNT_ID=$(aws sts get-caller-identity --query Account --output text)
export ITINERARYWATCH_INSTANCE="$(cat "$HOME/itinerarywatch-instance.json")"
REGION=$(jq -er .awsRegion <<<"$ITINERARYWATCH_INSTANCE")
QUALIFIER=$(jq -er .bootstrapQualifier <<<"$ITINERARYWATCH_INSTANCE")
REPOSITORY=$(jq -er .githubRepository <<<"$ITINERARYWATCH_INSTANCE")
export AWS_REGION="$REGION"
echo "$REGION $QUALIFIER $REPOSITORY"
```

- **`get-caller-identity` MUST show the new account's id.**
- **Both shells then hold the region as `$AWS_REGION`**, so that a later block marked "PowerShell
  and bash" runs unchanged in either.
- **The last line prints the region, the qualifier and the repository**, such as `eu-west-1 example
  example-owner/ItineraryWatch`. A blank value, or a `jq` error, means the file lacks it, and the
  bootstrap MUST NOT go on until all three print.

### 2.3 Check for GitHub's OIDC provider

**An account holds one OIDC provider per URL.** A new account has none; check anyway. PowerShell
and bash:

```bash
aws iam list-open-id-connect-providers --query "OpenIDConnectProviderList[].Arn" --output text
```

- **Expect nothing**, in a new account: go on; the deploy-role stack makes the provider.
- **If an ARN ending in `oidc-provider/token.actions.githubusercontent.com` is listed**, the stack
  MUST use it: add `-c githubOidcProviderExists=true` to step 2.8's command and to every later
  deploy of that stack ([`infra/README.md`](../infra/README.md#for-a-self-hoster)), and MUST NOT
  change that later. A deploy that leaves it out tries to make a second provider, fails, and rolls
  back. **Check that its client ids include `sts.amazonaws.com`**, once step 2.2 has set the
  account's id. PowerShell:

  ```powershell
  aws iam get-open-id-connect-provider --open-id-connect-provider-arn "arn:aws:iam::${AccountId}:oidc-provider/token.actions.githubusercontent.com" --query ClientIDList
  ```

  Bash:

  ```bash
  aws iam get-open-id-connect-provider --open-id-connect-provider-arn "arn:aws:iam::${ACCOUNT_ID}:oidc-provider/token.actions.githubusercontent.com" --query ClientIDList
  ```

### 2.4 Install the CDK app's dependencies

**Every later step of this section runs from `infra/`.**

PowerShell:

```powershell
Set-Location infra
uv sync --locked
```

Bash:

```bash
cd infra
uv sync --locked
```

**Expect** `uv` to install the pinned Python and packages, and to end with no error.

### 2.5 Make the instance's copies of the policies

**The files in `infra/policies/` are exactly what is applied to the upstream instance's account**
(D147 8), so they name its region, `us-east-2`, and its bootstrap qualifier, `itinwatch`. **The
instance MUST create its policies from copies that name its own** (D157), made here in a new
scratch folder outside the clone: every `us-east-2` becomes the instance's `awsRegion`, and every
`itinwatch` its `bootstrapQualifier`, both read in step 2.2. **The files in the repository MUST NOT
be changed.**

PowerShell:

```powershell
$Policies = Join-Path ([System.IO.Path]::GetTempPath()) ([System.IO.Path]::GetRandomFileName())
New-Item -ItemType Directory $Policies | Out-Null
foreach ($Name in "itinerarywatch-boundary", "itinerarywatch-cfn-exec", "itinerarywatch-cfn-exec-2") {
  (Get-Content -Raw "policies\$Name.json") -creplace "us-east-2", $Region -creplace "itinwatch", $Qualifier | Set-Content -Encoding ascii "$Policies\$Name.json"
}
$Originals = (Get-Content -Raw "policies\*.json") -join ""
$Copies = (Get-Content -Raw "$Policies\*.json") -join ""
"In policies/: us-east-2 $([regex]::Matches($Originals, 'us-east-2').Count), itinwatch $([regex]::Matches($Originals, 'itinwatch').Count)"
"In the copies: us-east-2 $([regex]::Matches($Copies, 'us-east-2').Count), itinwatch $([regex]::Matches($Copies, 'itinwatch').Count)"
```

Bash:

```bash
POLICIES="$(mktemp -d)"
for NAME in itinerarywatch-boundary itinerarywatch-cfn-exec itinerarywatch-cfn-exec-2; do
  sed -e "s/us-east-2/${REGION}/g" -e "s/itinwatch/${QUALIFIER}/g" "policies/${NAME}.json" > "${POLICIES}/${NAME}.json"
done
echo "In policies/: us-east-2 $(cat policies/*.json | grep -o us-east-2 | wc -l), itinwatch $(cat policies/*.json | grep -o itinwatch | wc -l)"
echo "In the copies: us-east-2 $(cat "$POLICIES"/*.json | grep -o us-east-2 | wc -l), itinwatch $(cat "$POLICIES"/*.json | grep -o itinwatch | wc -l)"
```

- **The first line counts every occurrence in the repository's files, and MUST show more than 0 of
  each**: it proves the count can find them.
- **The second counts every occurrence in the copies, in the whole of each file**, the ARNs and
  the `aws:RequestedRegion` conditions alike, **and MUST show 0 of each**, unless the instance
  chose `us-east-2` as its region or `itinwatch` as its qualifier, when that one's count is the
  first line's. Any other count means a copy was not made right: make them again, and MUST NOT go
  on.
- **The copies are read by step 2.6, and by "Changing a policy later" below.** A new window loses
  `$Policies` or `POLICIES`; run steps 2.2, 2.4 and this one again to make them anew.
- **Why copies, and not a script**: D157. A tested script that renders them MAY replace this step
  in a later story.

### 2.6 Create the three policies

**This creates `itinerarywatch-boundary`, `itinerarywatch-cfn-exec` and
`itinerarywatch-cfn-exec-2` from the copies** (D47), each tagged `project: itinerarywatch`, and
keeps their ARNs for step 2.7. **All three MUST exist before the bootstrap**: its execution role is
made with the two execution policies, and every role the stacks make needs the boundary.

PowerShell:

```powershell
$BoundaryArn = aws iam create-policy --policy-name itinerarywatch-boundary --policy-document "file://$Policies\itinerarywatch-boundary.json" --tags "Key=project,Value=itinerarywatch" --query Policy.Arn --output text
$CfnExecArn = aws iam create-policy --policy-name itinerarywatch-cfn-exec --policy-document "file://$Policies\itinerarywatch-cfn-exec.json" --tags "Key=project,Value=itinerarywatch" --query Policy.Arn --output text
$CfnExec2Arn = aws iam create-policy --policy-name itinerarywatch-cfn-exec-2 --policy-document "file://$Policies\itinerarywatch-cfn-exec-2.json" --tags "Key=project,Value=itinerarywatch" --query Policy.Arn --output text
$BoundaryArn
$CfnExecArn
$CfnExec2Arn
```

Bash:

```bash
BOUNDARY_ARN=$(aws iam create-policy --policy-name itinerarywatch-boundary --policy-document "file://${POLICIES}/itinerarywatch-boundary.json" --tags Key=project,Value=itinerarywatch --query Policy.Arn --output text)
CFN_EXEC_ARN=$(aws iam create-policy --policy-name itinerarywatch-cfn-exec --policy-document "file://${POLICIES}/itinerarywatch-cfn-exec.json" --tags Key=project,Value=itinerarywatch --query Policy.Arn --output text)
CFN_EXEC_2_ARN=$(aws iam create-policy --policy-name itinerarywatch-cfn-exec-2 --policy-document "file://${POLICIES}/itinerarywatch-cfn-exec-2.json" --tags Key=project,Value=itinerarywatch --query Policy.Arn --output text)
echo "$BOUNDARY_ARN"
echo "$CFN_EXEC_ARN"
echo "$CFN_EXEC_2_ARN"
```

- **Expect three ARNs**, `arn:aws:iam::<account>:policy/<name>`. An empty line means that
  `create-policy` failed, and the bootstrap MUST NOT go on until all three are printed.
- **If a policy already exists** (`EntityAlreadyExists`), as on a second run, its ARN is fixed by
  its name, and its variable MUST be set by hand: in PowerShell,
  `$CfnExecArn = "arn:aws:iam::${AccountId}:policy/itinerarywatch-cfn-exec"`, and in bash,
  `CFN_EXEC_ARN="arn:aws:iam::${ACCOUNT_ID}:policy/itinerarywatch-cfn-exec"`. If its document
  differs from the copy, update it as "Changing a policy later" says.

### 2.7 Bootstrap the account and region

**This creates the `CDKToolkit-<qualifier>` stack in the instance's region** with the instance's
own qualifier (D46): an S3 bucket for assets, an ECR repository, the SSM parameter
`/cdk-bootstrap/<qualifier>/version`, and five IAM roles, each tagged `project: itinerarywatch`.

- **`--cloudformation-execution-policies` MUST be given both execution policies' ARNs**, once
  each, so that the CloudFormation execution role holds them and not `AdministratorAccess` (D47).
- **`--custom-permissions-boundary` MUST NOT be given**: the bootstrap would put the boundary on its
  own execution role, which could then create nothing.
- **The qualifier and the toolkit stack's name MUST be given exactly as below**: the stacks look
  for the bootstrap under them, and `deploy.yml` derives the same two from the same value.

PowerShell:

```powershell
npx --yes aws-cdk@2.1149.0 bootstrap "aws://$AccountId/$Region" --qualifier $Qualifier --toolkit-stack-name "CDKToolkit-$Qualifier" --cloudformation-execution-policies $CfnExecArn --cloudformation-execution-policies $CfnExec2Arn --tags project=itinerarywatch
```

Bash:

```bash
npx --yes aws-cdk@2.1149.0 bootstrap "aws://${ACCOUNT_ID}/${REGION}" --qualifier "$QUALIFIER" --toolkit-stack-name "CDKToolkit-${QUALIFIER}" --cloudformation-execution-policies "$CFN_EXEC_ARN" --cloudformation-execution-policies "$CFN_EXEC_2_ARN" --tags project=itinerarywatch
```

- **Expect** the CDK CLI to print `Execution policies:` and the two ARNs, then that the environment
  is bootstrapped. **If it warns that it is using `AdministratorAccess`, or prints only one ARN**,
  an ARN was empty, and the bootstrap MUST be run again with both.
- **A notice that a newer version of the CDK CLI is available MAY be ignored**: the guide pins
  the version that `deploy.yml` uses, and MUST NOT be run with another.
- **If it stops at once with `Not enough arguments following: cloudformation-execution-policies`**,
  both ARN variables are empty in this window, such as when step 2.6 ran in another one; nothing
  was made. Run step 2.2 again, set the three variables by hand as step 2.6's last bullet says,
  check each with `aws iam get-policy --policy-arn <its ARN> --query Policy.PolicyName --output
  text`, which prints its name, then run the bootstrap again.

### 2.8 Deploy the deploy-role stack

**This creates GitHub's OIDC provider (unless step 2.3 found one) and the role
`itinerarywatch-github-deploy`**, with the boundary, through the scoped execution role. The role
trusts only the fork's `main`, by GitHub's immutable subject made of the instance's
`githubRepository`, `githubOwnerId` and `githubRepositoryId` (section 3.1). **The CDK app checks
every value of the file first**, and stops naming any that is missing or malformed, before anything
is deployed.

PowerShell:

```powershell
npx --yes aws-cdk@2.1149.0 deploy itinerarywatch-deploy-role --exclusively --toolkit-stack-name "CDKToolkit-$Qualifier"
```

Bash:

```bash
npx --yes aws-cdk@2.1149.0 deploy itinerarywatch-deploy-role --exclusively --toolkit-stack-name "CDKToolkit-${QUALIFIER}"
```

- **`--exclusively` MUST be given**: without it, the CDK CLI builds every stack's assets, the
  application stack's Rust functions among them, which needs `cargo-lambda` or Docker on your
  computer and fails without them. The deploy-role stack has no assets and depends on no other
  stack, so this deploys it alone and builds nothing.
- **Add `-c githubOidcProviderExists=true` if step 2.3 found the provider.**
- **Expect** the CDK CLI to show the IAM changes and ask for approval: read them, then answer `y`.
  It ends with the output `DeployRoleArn`.
- **An `AccessDenied` names the action and the resource the execution policy lacks**; a synthesis
  error names the instance's value at fault. Fix it, then run the command again.

### 2.9 Read the role's ARN

PowerShell:

```powershell
$RoleArn = aws cloudformation describe-stacks --stack-name itinerarywatch-deploy-role --region $Region --query "Stacks[0].Outputs[?OutputKey=='DeployRoleArn'].OutputValue" --output text
$RoleArn
```

Bash:

```bash
ROLE_ARN=$(aws cloudformation describe-stacks --stack-name itinerarywatch-deploy-role --region "$REGION" --query "Stacks[0].Outputs[?OutputKey=='DeployRoleArn'].OutputValue" --output text)
echo "$ROLE_ARN"
```

**Expect** `arn:aws:iam::<account>:role/itinerarywatch-github-deploy`. Section 3.3 stores it.

### 2.10 API Gateway's service-linked role

**API Gateway needs its service-linked role, `AWSServiceRoleForAPIGateway`, before the stack can make
the API's custom domain**, and AWS makes it only the first time a custom domain is made in the
account. **The execution policy MUST NOT make it** (D47, D160): a service-linked role is IAM, which
the policy keeps to the roles the stacks name, so a new account's first deploy otherwise fails on
`ApiDomain` with `Caller does not have permissions to create a Service Linked Role`
(E0.9-T05-S01). Make it yourself, once, PowerShell and bash:

```bash
aws iam create-service-linked-role --aws-service-name ops.apigateway.amazonaws.com --query Role.RoleName --output text
```

**Expect `AWSServiceRoleForAPIGateway`.** An error that the role name has been taken means the
account already holds it, which is as good. It is AWS's own role, with a policy AWS sets, and it is
not the instance's: the teardown leaves it.

### Redeploying the deploy role

**When a change merged from upstream alters the deploy-role stack, such as its trust policy, you
redeploy it from your computer**, as in step 2.8 and with its `--exclusively`, from `infra/` on an
up-to-date `main`, with step
2.2 run first in the same window and the same `-c githubOidcProviderExists=true` if step 2.3 needed
it. **CI MUST NOT deploy it.** The role keeps its name and ARN, so the secrets do not change. Then
run the newest failed deploy run again; only the newest run on `main` MAY be run again, since a
re-run deploys its original commit.

### Changing a policy later

**A change merged from upstream that changes a file in `infra/policies/` MUST be applied to the
instance's account by you**, from your computer, before the deploy that needs it, from new copies
made exactly as step 2.5 makes them (D157). The ARNs do not change, so the bootstrap does not need
running again. **Each policy that changed MUST be updated; one that did not MUST be left alone**, so
that its versions are not spent.

**Run steps 2.2, 2.4 and 2.5 first**, in one window, and check step 2.5's counts. Then, for each
changed policy, here `itinerarywatch-cfn-exec`:

PowerShell:

```powershell
aws iam list-policy-versions --policy-arn "arn:aws:iam::${AccountId}:policy/itinerarywatch-cfn-exec" --query "Versions[].[VersionId,IsDefaultVersion]" --output text
aws iam create-policy-version --policy-arn "arn:aws:iam::${AccountId}:policy/itinerarywatch-cfn-exec" --policy-document "file://$Policies\itinerarywatch-cfn-exec.json" --set-as-default
```

Bash:

```bash
aws iam list-policy-versions --policy-arn "arn:aws:iam::${ACCOUNT_ID}:policy/itinerarywatch-cfn-exec" --query "Versions[].[VersionId,IsDefaultVersion]" --output text
aws iam create-policy-version --policy-arn "arn:aws:iam::${ACCOUNT_ID}:policy/itinerarywatch-cfn-exec" --policy-document "file://${POLICIES}/itinerarywatch-cfn-exec.json" --set-as-default
```

- **The other two are updated the same way**, with `itinerarywatch-cfn-exec-2` or
  `itinerarywatch-boundary` in place of `itinerarywatch-cfn-exec` in both the ARN and the file
  name.
- **IAM keeps at most five versions of a policy.** When `list-policy-versions` shows five, the
  oldest version that is not the default MUST be deleted first, with `aws iam
  delete-policy-version --policy-arn <the same ARN> --version-id <its id, such as v1>`.
- **A widened boundary MUST be applied before the deploy that needs it**, and a narrowed one only
  after the deploy that stops needing it, so that no running role loses a permission it uses.
- **The new version takes effect at once.** An earlier one MAY be restored with `aws iam
  set-default-policy-version --policy-arn <the same ARN> --version-id <its id>`.

## 3. The fork, its secrets and its variable

### 3.1 GitHub's immutable OIDC subject

**The deploy role trusts only the subject
`repo:<owner>@<owner id>/<name>@<repository id>:ref:refs/heads/main`**, GitHub's immutable form, so
that a repository deleted and made again under the same name cannot assume it (D50,
[`infra/README.md`](../infra/README.md#what-is-here)). **The fork MUST have it switched on.** Check,
PowerShell and bash:

```bash
gh api repos/example-owner/ItineraryWatch/actions/oidc/customization/sub
```

- **Expect `use_immutable_subject` to be `true`**, and `sub_claim_prefix` to be
  `repo:<owner>@<githubOwnerId>/<name>@<githubRepositoryId>`, with section 1.5's ids.
- **A fork made on 2026-12-12 had it `true` already** (E0.9-T05-S01): GitHub gives the immutable
  subject by default to a repository created after 2026-07-15, so a new fork needs nothing here.
- **If it is `false`, it MUST be switched on before the first deploy.** The call, from GitHub's
  documentation on OpenID Connect's subject claims, PowerShell and bash, which was not needed in
  E0.9-T05-S01 and so has not been run from this guide:

  ```bash
  gh api --method PUT repos/example-owner/ItineraryWatch/actions/oidc/customization/sub -F use_default=true -F use_immutable_subject=true
  ```

  Then run the check again: it MUST show `true`. Until it is on, the deploy fails with `Not
  authorized to perform sts:AssumeRoleWithWebIdentity`.
- **Once step 2.8 has deployed the role, its subject MUST equal GitHub's, case for case**, or the
  first deploy fails with `Not authorized to perform sts:AssumeRoleWithWebIdentity`. This compares
  them and prints neither, in section 2.2's window, PowerShell:

  ```powershell
  $RoleSub = (aws iam get-role --role-name itinerarywatch-github-deploy --query "Role.AssumeRolePolicyDocument.Statement[0].Condition.StringEquals" --output json | ConvertFrom-Json).'token.actions.githubusercontent.com:sub'
  $GitHubSub = (gh api repos/$Repository/actions/oidc/customization/sub | ConvertFrom-Json).sub_claim_prefix + ":ref:refs/heads/main"
  "exact: $($RoleSub -ceq $GitHubSub)  ignoring case: $($RoleSub -ieq $GitHubSub)"
  ```

  Bash:

  ```bash
  ROLE_SUB=$(aws iam get-role --role-name itinerarywatch-github-deploy --query "Role.AssumeRolePolicyDocument.Statement[0].Condition.StringEquals.\"token.actions.githubusercontent.com:sub\"" --output text)
  GITHUB_SUB="$(gh api "repos/${REPOSITORY}/actions/oidc/customization/sub" --jq .sub_claim_prefix):ref:refs/heads/main"
  [ "$ROLE_SUB" = "$GITHUB_SUB" ] && echo "exact: True" || echo "exact: False"
  [ "${ROLE_SUB,,}" = "${GITHUB_SUB,,}" ] && echo "ignoring case: True" || echo "ignoring case: False"
  ```

  **Expect `exact: True`.** `False` with `ignoring case: True` means `githubRepository`'s case
  differs from GitHub's: write it by command as section 2.1 does, set the variable again (section
  3.3), and redeploy the deploy role ("Redeploying the deploy role").
- **No job MAY name a GitHub environment**: a job that does gets another subject, which the trust
  policy refuses. The fork's workflows name none.

### 3.2 The instance's values

**`ITINERARYWATCH_INSTANCE` holds 17 required keys and one optional one, `webWorkerName`, and no
other key MAY be present**:
a missing, unknown or malformed key stops synthesis and the web build, naming it
([`infra/README.md`](../infra/README.md#the-instances-values) gives each key's checks). **None is a
secret, and none MAY be one**: the web app's part is built into the page every visitor loads.

| Key | What to put | Where it comes from | Filled in |
| --- | --- | --- | --- |
| `domain` | The domain the web app is served at, such as `example.com`: lowercase, two or more labels | Section 1.3 | Section 2.1 |
| `apiDomainName` | The API's domain, such as `api.example.com`, in the same zone | Your choice | Section 2.1 |
| `webOrigin` | `https://` and `domain`, such as `https://example.com`, with no path or trailing slash | `domain` | Section 2.1 |
| `clerkIssuer` | Clerk's Frontend API URL, such as `https://clerk.example.com` | Clerk's API keys page (section 5.5) | Section 5.5 |
| `clerkPublicKey` | Clerk's PEM public key, with its newlines written as `\n` and one at its end | Clerk's API keys page (section 5.5) | Section 5.5 |
| `clerkPublishableKey` | Clerk's production publishable key, `pk_live_` and the rest | Clerk's API keys page (section 5.5) | Section 5.5 |
| `clerkFrontendApiOrigin` | The same origin as `clerkIssuer`, such as `https://clerk.example.com` | Clerk's API keys page (section 5.5) | Section 5.5 |
| `emailDomain` | The domain the summaries are sent from, such as `example.com`; the stack makes it SES's identity | Your choice | Section 2.1 |
| `emailSender` | The address they are sent from, at `emailDomain` exactly, such as `summaries@example.com`; it needs no mailbox | Your choice | Section 2.1 |
| `awsRegion` | The AWS region every resource is in, such as `eu-west-1` | Your choice | Section 2.1 |
| `checkerScheduleTime` | The UTC time the day's checks start, `HH:MM`, from `00:00` to `11:45`, such as `09:30` | Your choice | Section 2.1 |
| `apiCertificateId` | The id, the lowercase UUID after `certificate/`, of the API's ACM certificate; `null` for none, which leaves the API unreachable | Section 7 | `null` in section 2.1, the id in section 7 |
| `cloudflareZoneId` | The Cloudflare zone's id, 32 lowercase hexadecimal characters; `null` when the DNS is not on Cloudflare | Section 4.1 | Section 4.1 |
| `githubRepository` | The fork's `owner/name`, exactly as section 1.5 prints it, in the same case | Section 1.5 | Section 2.1 |
| `githubOwnerId` | The fork's owner's numeric id, as a string or a number | Section 1.5 | Section 2.1 |
| `githubRepositoryId` | The fork's numeric id, as a string or a number | Section 1.5 | Section 2.1 |
| `bootstrapQualifier` | CDK's bootstrap qualifier, 1 to 10 lowercase letters and digits, such as `example`; it names the bootstrap's bucket, so it MUST be lowercase | Your choice | Section 2.1 |
| `webWorkerName` | Optional: the web app's Worker's name, 1 to 63 lowercase letters, digits and hyphens, not starting or ending with a hyphen; left out, it is `itinerarywatch-web` | Your choice (section 1.3) | Section 2.1, only when section 1.3 needs it |

### 3.3 Set the two AWS secrets and the variable

**`AWS_DEPLOY_ROLE_ARN` and `AWS_ACCOUNT_ID` MUST be repository secrets, not variables** (D92):
neither is a credential, but a variable is printed in clear in every log that reads it, and the
fork's logs are public. `deploy.yml` reads the first; `check-run.yml`, `history-show.yml`,
`rehearsal-run.yml` and `summary-run.yml` read the second. **`ITINERARYWATCH_INSTANCE` is the one
variable**, the file as it is. Run this in section 2's window.

PowerShell:

```powershell
gh secret set AWS_ACCOUNT_ID --repo $Repository --body $AccountId
gh secret set AWS_DEPLOY_ROLE_ARN --repo $Repository --body $RoleArn
Get-Content -Raw "$HOME\itinerarywatch-instance.json" | gh variable set ITINERARYWATCH_INSTANCE --repo $Repository
```

Bash:

```bash
gh secret set AWS_ACCOUNT_ID --repo "$REPOSITORY" --body "$ACCOUNT_ID"
gh secret set AWS_DEPLOY_ROLE_ARN --repo "$REPOSITORY" --body "$ROLE_ARN"
gh variable set ITINERARYWATCH_INSTANCE --repo "$REPOSITORY" < "$HOME/itinerarywatch-instance.json"
```

**Expect** a line from `gh` for each, saying it set the secret or the variable. **In the web
interface instead**: the fork, then Settings, then Secrets and variables, then Actions; secrets in
the Secrets tab, the variable in the Variables tab with the file's whole text as its value.

### 3.4 Changing a value later

**Every change to a value MUST be made in the file and in the variable together**, never in a
committed file: edit the file, then run the variable's line of section 3.3 again. **This guide
changes the file in sections 4.1, 5.5 and 7.3**, and each says to set the variable again. A deploy
reads the variable as it is when the deploy runs. **A changed `bootstrapQualifier` or `awsRegion`
needs a new bootstrap and new policies; a changed GitHub key needs the deploy-role stack
redeployed** ("Redeploying the deploy role").

## 4. Cloudflare: the zone, its tokens, and Email Routing

### 4.1 The zone's id

**In Cloudflare's dashboard, the domain's zone, then Overview: the API section's Zone ID**, 32
lowercase hexadecimal characters. It is not secret. **The account named at the top MUST be the
instance's own** (section 1.3) before it is copied: a domain that is also a zone in another account
shows the same name and another id there, and an id copied from the other account made the first
deploy of E0.9-T05-S01 fail at the CNAME with `Cloudflare refused the call to list the records: HTTP
403`. **Put it in the file as `cloudflareZoneId`, and set the variable again** (section 3.3's last
line). This writes it from a prompt, with no hand edit, in section 2.2's window, PowerShell:

```powershell
$Values = Get-Content -Raw "$HOME\itinerarywatch-instance.json" | ConvertFrom-Json
$Values.cloudflareZoneId = (Read-Host "Zone ID").Trim()
$Values.cloudflareZoneId -cmatch '^[0-9a-f]{32}$'
if ($Values.cloudflareZoneId -cmatch '^[0-9a-f]{32}$') { $Values | ConvertTo-Json | Set-Content -Encoding ascii "$HOME\itinerarywatch-instance.json" }
```

**Expect `True`**: the file is written only then. Bash, which writes it only when the id has its
shape:

```bash
read -r -p "Zone ID: " ZONE_ID
[[ $ZONE_ID =~ ^[0-9a-f]{32}$ ]] && jq --arg id "$ZONE_ID" '.cloudflareZoneId = $id' "$HOME/itinerarywatch-instance.json" > "$HOME/itinerarywatch-instance.json.new" && mv "$HOME/itinerarywatch-instance.json.new" "$HOME/itinerarywatch-instance.json"
```

**The apex MUST hold no A, AAAA or CNAME record before the first deploy**: the web app's Worker
takes the domain itself as its custom domain, and in CI wrangler replaces such a record with no
prompt ([`web/README.md`](../web/README.md#a-record-already-at-the-zones-apex)). In the zone, DNS,
then Records: **expect no record of those types named `example.com`**; delete any you find, such as
a parking record. MX and TXT records at the apex, such as Email Routing's, are not affected.

### 4.2 The account's name

**The Cloudflare account's name MUST NOT hold an email address**, and Cloudflare names a new account
after its owner's address by default. Its name could reach the fork's public deploy log in a
message from Cloudflare's API ([`web/README.md`](../web/README.md#how-it-deploys)). **Rename it in
the account's settings before section 4.4 if it does**: Manage Account, then General, then
Account details, Account name.

### 4.3 The DNS token: `CLOUDFLARE_API_TOKEN`

**This token lets `deploy.yml` write the API's one CNAME itself** (D116), and nothing else:

1. **Make it, as an Account API token** (D220), in the instance's account: Account settings, then
   Access management, then Account API tokens, as Terry saw it on 2026-12-16; Cloudflare's page
   gives Manage account, then Account API tokens
   (<https://developers.cloudflare.com/fundamentals/api/get-started/account-owned-tokens/>, read
   2026-12-16). Then Create token, and **name it** `itinerarywatch-dns`: the name is only a label,
   and section 9.9 deletes it by it. Start from scratch, with the scope Specified Domains, **the
   instance's zone only**, and one permission, DNS, Edit. Nothing else is added. Review token, where
   it reads `DNS Write`, then Create token. **Expect** the token's value, shown once.
2. **Store it only as the fork's repository secret `CLOUDFLARE_API_TOKEN`**: not in a file, a
   message, a note or a password manager an agent can read. `gh` prompts for it, so that it is in
   no command line or shell history. PowerShell and bash:

   ```bash
   gh secret set CLOUDFLARE_API_TOKEN --repo example-owner/ItineraryWatch
   ```

**Without it, or with `cloudflareZoneId` `null`**, the deploy skips the CNAME with a notice, and the
CNAME `api` MUST be added by hand after each first deploy that makes the domain: its target is the
`itinerarywatch-app` stack's output `ApiDomainTarget`, DNS only, TTL Auto, which this prints, in
section 2.2's window. PowerShell and bash:

```bash
aws cloudformation describe-stacks --stack-name itinerarywatch-app --region "$AWS_REGION" --query "Stacks[0].Outputs[?OutputKey=='ApiDomainTarget'].OutputValue" --output text
```

**Once the token is in place, the next deploy keeps a record that is already right**, and writes
nothing.

### 4.4 The Workers token: `CLOUDFLARE_WORKERS_TOKEN` and `CLOUDFLARE_ACCOUNT_ID`

**This token lets `deploy.yml`'s `web` job deploy the web app** (D120 3, D126 3), with exactly two
permissions:

| Scope | Permission | Its name in the API |
| --- | --- | --- |
| Entire Account | Workers, Admin | `Workers Admin` |
| Specified Domains: the instance's zone | Workers Routes, Edit | `Workers Routes Write` |

1. **Make it, as an Account API token**, on section 4.3's page: Create token, named
   `itinerarywatch-workers`, then Start from scratch, with the first permission above on its scope;
   then Add policy, with the second on its own. **Workers, Admin is needed since the first deploy
   creates the Worker**, which Workers, Editor cannot
   (<https://developers.cloudflare.com/workers/authorization/workers/>, read 2026-12-16). **The
   dashboard labels another group, "Workers Scripts", Legacy**: it MUST NOT be chosen (D220).
   **Workers, Admin was seen to create, deploy and delete a Worker** in E0.11-T02-S01's walk on
   2026-12-17, with the token the setup command made
   ([docs/runs/v0.11-loose-ends.md](runs/v0.11-loose-ends.md)); **a token made by hand with these
   two permissions was not itself walked**. **Terry's live site's token, which holds Workers,
   Editor, deployed its existing Worker the same day** (E0.11-T02-S02); this guide's token takes
   Admin. [`web/README.md`](../web/README.md#the-tokens-permissions-from-cloudflares-documentation)
   says what that shows and does not show.
   **What the form shows** (as Terry saw it on 2026-12-17): **both Workers and Workers Routes are
   listed under Developer Platform**. **The Workers
   row offers four rights**, Metadata Read-only, Content Read-only, Editor and Admin, and this
   guide takes Admin. **The box for Workers Routes says Edit, and the review page says
   `Workers Routes Write`**: they are the same right, the dashboard's name and the API's (as in
   section 4.3, where DNS, Edit reads `DNS Write`).
   **The "Edit Cloudflare Workers" template MUST NOT be used**, and **the token MUST NOT be given User
   Details Read or any DNS permission**
   ([`web/README.md`](../web/README.md#the-tokens-permissions-from-cloudflares-documentation)
   says why, of each of these). Review token, then Create token.
2. **Store it only as the secret `CLOUDFLARE_WORKERS_TOKEN`**, as in section 4.3. PowerShell and
   bash:

   ```bash
   gh secret set CLOUDFLARE_WORKERS_TOKEN --repo example-owner/ItineraryWatch
   ```

3. **Store the account's id as the secret `CLOUDFLARE_ACCOUNT_ID`** (D92), from Workers & Pages,
   then Account Details, then the copy button beside Account ID
   (<https://developers.cloudflare.com/fundamentals/account/find-account-and-zone-ids/>).
   PowerShell and bash:

   ```bash
   gh secret set CLOUDFLARE_ACCOUNT_ID --repo example-owner/ItineraryWatch
   ```

**If either is missing, the web job skips its deploy with a notice** and succeeds, and the web app
is not served.

### 4.5 Email Routing, if wanted

**An instance's privacy page names a contact address** (section 8.2), and Cloudflare Email Routing
MAY receive it and forward it to a mailbox you choose, as the upstream instance does (D134). **It
is optional.** In the zone: Email, then Email Routing, then enable it and let Cloudflare add its MX
and TXT records; then Routing rules, Create address, such as `privacy@example.com`, with a
destination address, which Cloudflare asks you to verify by email. **Expect** the rule to show
Active. **The destination address MUST NOT be written anywhere in the fork.**

## 5. Clerk: the production instance, its claims and its first admin

**Each instance MUST have a Clerk application of its own, used through its production instance
only** (D114): a production instance accepts only its own domain, and the web app signs in on it.
Clerk's dashboard changes its layout from time to time; the settings below are named as Clerk
names them.

### 5.1 The application and its production instance

1. **Make the application**: in Clerk's dashboard, Create application, with a name, and Email as a
   sign-in option. **Expect** a new application, on its development instance.
2. **Make its production instance**: switch the instance to Production, then create it, with the
   instance's `domain`, `example.com`, as its domain. **Expect first a Setup checklist** offering
   environment variables for a framework, with `CLERK_SECRET_KEY` among them, which Clerk says it
   shows only once: **the secret key MUST NOT be copied anywhere**, since ItineraryWatch uses
   none, and the publishable key is read in section 5.5. Under its Domains, Add DNS records,
   choose Connect. **Expect** Clerk to list DNS records to add, on its Domains page: CNAMEs for
   `clerk` (the Frontend API), `accounts` (the Account Portal), `clkmail`, `clk._domainkey` and
   `clk2._domainkey`.
3. **Add each record in Cloudflare's DNS**: the zone, then DNS, then Records, then Add record, of
   the type, name and target Clerk shows, **DNS only, the grey cloud, never proxied**, TTL Auto.
   If Clerk also lists a `_dmarc` record, add it too; section 6.2 then adds none.
4. **Verify them**: on Clerk's Domains page, verify the configuration. **Expect** each record to
   show verified, then Clerk to issue its certificates, which MAY take some minutes.

**Every setting below MUST be made on the production instance**, not the development one.

### 5.2 Sign-in with a password

**Password sign-in is the one an instance MUST offer** (D147 7). In the sidebar, Users, then under
Configure, User & authentication: **Email address on, used to sign in and verified at sign-up with
an email code; Password on.** Other sign-in methods MAY stay off.

### 5.3 Google sign-in, if wanted

**Google sign-in is optional.** Clerk's production instance MUST use your own Google OAuth client:

1. **In Google Cloud's console**, in a project of your own: an OAuth consent screen, then an OAuth
   client of type Web application, whose one authorized redirect URI is the instance's Frontend API
   followed by `/v1/oauth_callback`, such as `https://clerk.example.com/v1/oauth_callback`, with the
   scopes `openid`, `email` and `profile` (D114).
2. **In Clerk**, on the SSO connections page (Users, then Configure), add Google with custom
   credentials: the client's id and secret. **The secret MUST be kept in Clerk only.**
3. **While Google's app is in Testing status, only a Google account on its test-user list can sign
   in with Google**; publishing it needs a home page and a privacy policy, which MUST be the
   instance's own (section 8.2).

### 5.4 Invite-only sign-up

**An instance with no open registration (D3) MUST set its sign-up mode to Invite-only** (Clerk's
`restricted` mode): in the sidebar, Users, then under Configure, Access mode (once named
Restrictions), then Invite-only, with no allowlist (D114). Sign-up is then possible only through an
invitation's link. **Whether Hobby offers it is not proved**: the first fresh instance set up
from this guide (E0.9-T05-S01, 2026-12-12) chose it with no upgrade asked, but its application was
made in a Clerk workspace already on a paid plan. **If Access mode offers Invite-only only after an
upgrade, Pro is the fallback** (section 1.6's table gives its price): an instance MUST NOT run with
open sign-up instead. **Expect** three choices,
Waitlist, Invite-only and Open, with Invite-only shown selected once chosen.

### 5.5 The session token's claims, and the instance's four Clerk values

1. **On the Sessions page, Customize session token, set the claims to exactly this**, and save
   (D106, D150, D154, [`docs/research/clerk.md`](research/clerk.md#7-the-admin-claim-from-public-metadata)):

   ```json
   {
     "email": "{{user.primary_email_address}}",
     "admin": "{{user.public_metadata.admin}}"
   }
   ```

   **Each shortcode MUST be the whole string, never inside a longer one**, so that `admin` keeps its
   JSON type. The API reads the address from `email`, and makes a caller an admin only when `admin`
   is the JSON value `true`.
2. **On the Account Portal page, Redirects tab, set the three fallbacks**, after sign-up, after
   sign-in and after a logo click, **to the web app's address, `example.com/`** (D120 9). **Each box
   already shows `https://` in front, and refuses an address that starts with it**, with Clerk's
   words, for the first: "Please enter the After sign-up fallback without 'https://' at the
   beginning" (seen 2026-12-17). An
   invitation opens the Account Portal with no redirect of its own, and lands here.
3. **On the API keys page, read the four values**: Developer, then API keys, then **View Clerk
   API keys**. **Enable API keys MUST NOT be chosen**: that page of the same name is Clerk's
   product for an application's own users' keys, which ItineraryWatch does not use
   (`docs/research/clerk.md`, section 2):
   - **The publishable key**, `pk_live_` and the rest: `clerkPublishableKey`.
   - **Show API URLs, the Frontend API URL**, such as `https://clerk.example.com`: both
     `clerkIssuer` and `clerkFrontendApiOrigin`, copied exactly, with no trailing slash. It is
     `https://clerk.` and the instance's `domain`, the `clerk` CNAME of section 5.1, and MAY be
     typed so where the page does not show it.
   - **Show JWT public key, the PEM Public Key block**: save it, from `-----BEGIN PUBLIC KEY-----` to
     `-----END PUBLIC KEY-----`, as `clerk-public-key.pem` in your home folder. It is public, not a
     secret (D106). It is below the secret keys on the same page. **Check first that no file of
     that name exists**, as for the values file in section 2.1; then, in PowerShell, copy the
     block and save it from the clipboard with `Get-Clipboard -Raw | Set-Content -Encoding ascii
     "$HOME\clerk-public-key.pem"`, and `(Get-Content "$HOME\clerk-public-key.pem")[0]` MUST print
     `-----BEGIN PUBLIC KEY-----`.
   - **The secret key MUST NOT be copied anywhere**: ItineraryWatch uses none.
4. **Put the three text values in the file** by hand, opening it by its path, such as
   `notepad "$HOME\itinerarywatch-instance.json"` (Notepad started on its own opens an empty
   document), and closing the editor before the commands below; then the PEM key with them,
   which write its newlines as `\n` and end it with exactly one, as the check requires: a key
   saved with a blank line at its end, as a copy from Clerk's page can be, fails the check
   otherwise (E0.9-T05-S01).

   PowerShell:

   ```powershell
   $Key = ((Get-Content -Raw "$HOME\clerk-public-key.pem") -replace "`r", "").TrimEnd() + "`n"
   $Values = Get-Content -Raw "$HOME\itinerarywatch-instance.json" | ConvertFrom-Json
   $Values.clerkPublicKey = $Key
   $Values | ConvertTo-Json | Set-Content -Encoding ascii "$HOME\itinerarywatch-instance.json"
   ```

   Bash:

   ```bash
   jq --rawfile key "$HOME/clerk-public-key.pem" '.clerkPublicKey = ($key | gsub("\r"; "") | sub("\\s+$"; "")) + "\n"' "$HOME/itinerarywatch-instance.json" > "$HOME/itinerarywatch-instance.json.new"
   mv "$HOME/itinerarywatch-instance.json.new" "$HOME/itinerarywatch-instance.json"
   ```

5. **Set the variable again** (section 3.3's last line). **Expect** the variable, on the fork's
   Settings, Secrets and variables, Actions, Variables tab, to show the new values.

### 5.6 The first admin

**This is done in section 8.6, after the first sign-in**, and is described here with the rest of
Clerk's settings. An admin sees the instance's `/admin` and gets the failure alerts (D147 1 and
3).

1. **In Clerk's dashboard, Users, then your user, then Metadata: set its public metadata to exactly
   `{"admin": true}`**, and save. Public metadata is set from the dashboard only, never by the
   user.
2. **Then sign out of the web app and sign in once more.** A token carries a changed claim within
   about a minute, and the sign-in's `POST /login` records the user as an admin, which the notifier
   reads to send the alerts (D147 3).
3. **More than one admin MAY exist**, each marked the same way. **A user whose `admin` is removed
   keeps getting alerts until they next sign in** (D147 3).

## 6. SES: the domain's identity and the sandbox's addresses

**The stack makes SES's domain identity for `emailDomain` itself**, with Easy DKIM, on the first
deploy; its three DKIM records are the stack's outputs, and are added in section 6.2 once that
deploy has run. **A new account's SES is in its sandbox**, where it sends only to verified
addresses, at most 200 emails a day and 1 a second. **This guide keeps the instance in the
sandbox**; asking AWS for production access is outside it (D96, D119).

### 6.1 Verify each address that will receive email

**Every address that ItineraryWatch emails MUST be verified while SES is in its sandbox**: each
user's, before their first summary, and each admin's, before their first alert; a send to an
address not verified fails (D104, D153). **Verify your own now**, the one you will sign in with,
with the address in place of `<address>`. PowerShell and bash, in section 2.2's window:

```bash
aws sesv2 create-email-identity --email-identity <address> --tags "Key=project,Value=itinerarywatch" --region "$AWS_REGION"
```

- **SES then emails the address a link**, which its owner MUST click within 24 hours, or the
  request lapses and is sent again from the identity's page in SES's console, Send verification
  email.
- **Check it**: it MUST print `true` once the link is clicked. PowerShell and bash:

  ```bash
  aws sesv2 get-email-identity --email-identity <address> --region "$AWS_REGION" --query "VerifiedForSendingStatus"
  ```

- **No send depends on the tag** (D102), and every resource of the project carries it (D46).
- **Verify the address exactly as ItineraryWatch will store it**: SES matches it as written, so
  `Name@example.com` verified does not cover `name@example.com`. **From v0.10 ItineraryWatch stores
  a user's address in lower case from their first sign-in** (D164, D200), whatever case Clerk gives
  it in, so the address verified MUST be the lower-case form.

### 6.2 The domain's DKIM and DMARC records, after the first deploy

**Section 8.5 sends you here once the first deploy has made the identity.** PowerShell and bash, in
section 2.2's window:

```bash
aws cloudformation describe-stacks --stack-name itinerarywatch-app --region "$AWS_REGION" --query "Stacks[0].Outputs[?starts_with(OutputKey, 'DkimRecord')].[OutputKey,OutputValue]" --output table
```

**Expect six rows**, `DkimRecord1Name` and `DkimRecord1Value` to `DkimRecord3Name` and
`DkimRecord3Value`: each name is a record's name, such as `<token>._domainkey.example.com`, and its
value the target, such as `<token>.dkim.amazonses.com`. In Cloudflare's dashboard, the zone, then
DNS, then Records, then Add record, once for each:

| Type | Name | Target or content | Proxy status | TTL |
| --- | --- | --- | --- | --- |
| `CNAME` | `DkimRecord1Name`'s value | `DkimRecord1Value`'s value | DNS only | Auto |
| `CNAME` | `DkimRecord2Name`'s value | `DkimRecord2Value`'s value | DNS only | Auto |
| `CNAME` | `DkimRecord3Name`'s value | `DkimRecord3Value`'s value | DNS only | Auto |
| `TXT` | `_dmarc` | `v=DMARC1; p=none` | Not offered | Auto |

- **Each CNAME MUST be DNS only, the grey cloud**: SES reads the records itself.
- **Add the `_dmarc` record only if the zone holds none yet**, such as one Clerk asked for in
  section 5.1. It MUST NOT carry a `rua` tag, which would publish an address.
- **Then wait for SES to verify the domain**, usually within minutes and at most 72 hours.
  PowerShell and bash:

  ```bash
  aws sesv2 get-email-identity --email-identity example.com --region "$AWS_REGION" --query "[VerifiedForSendingStatus, DkimAttributes.Status]" --output text
  ```

  **Expect `True` and `SUCCESS`.** `False` and `PENDING` means SES has not seen the records yet;
  `FAILED` or `TEMPORARY_FAILURE` means a record is wrong or proxied.

## 7. The API's certificate

**The API's certificate is yours, made outside CloudFormation before the deploy that uses it, and
the stack imports it by its id** (D115): a deploy MUST NOT wait on a DNS record of yours. It MUST be
in the instance's `awsRegion`, for `apiDomainName`, with DNS validation and the tag
`project: itinerarywatch`. Run this in section 2.2's window.

### 7.1 Request it

PowerShell:

```powershell
$ApiDomain = $Instance.apiDomainName
$CertArn = aws acm request-certificate --domain-name $ApiDomain --validation-method DNS --region $Region --tags "Key=project,Value=itinerarywatch" --query CertificateArn --output text
```

Bash:

```bash
CERT_ARN=$(aws acm request-certificate --domain-name "$(jq -er .apiDomainName <<<"$ITINERARYWATCH_INSTANCE")" --validation-method DNS --region "$REGION" --tags Key=project,Value=itinerarywatch --query CertificateArn --output text)
```

**The ARN holds the account id: it MUST NOT be printed into anything you share** (D92).

### 7.2 Add its validation record, and wait for it to be issued

PowerShell:

```powershell
aws acm describe-certificate --certificate-arn $CertArn --region $Region --query "Certificate.DomainValidationOptions[0].ResourceRecord" --output table
```

Bash:

```bash
aws acm describe-certificate --certificate-arn "$CERT_ARN" --region "$REGION" --query "Certificate.DomainValidationOptions[0].ResourceRecord" --output table
```

- **Expect a record's `Name`, `Type` `CNAME` and `Value`**; if the table is empty, ACM has not
  made it yet, and the command is run again a minute later.
- **Add it in Cloudflare's DNS**: the zone, then DNS, then Records, then Add record, type `CNAME`,
  that name and that target, **DNS only**, TTL Auto. **It MUST stay in place**: ACM renews the
  certificate through it.
- **Then wait until it is issued**, usually within minutes. PowerShell:

  ```powershell
  aws acm describe-certificate --certificate-arn $CertArn --region $Region --query Certificate.Status --output text
  ```

  Bash:

  ```bash
  aws acm describe-certificate --certificate-arn "$CERT_ARN" --region "$REGION" --query Certificate.Status --output text
  ```

  **It MUST print `ISSUED` before section 7.3.**

### 7.3 Put its id in the values

**The id is the UUID after `certificate/` in the ARN, never the ARN** (D115). PowerShell:
`$CertArn.Split("/")[-1]`; bash: `echo "${CERT_ARN##*/}"`. **Put it in the file as
`apiCertificateId`, and set the variable again** (section 3.3's last line). These write it with no
copying by hand, in section 2.2's window, PowerShell:

```powershell
$Values = Get-Content -Raw "$HOME\itinerarywatch-instance.json" | ConvertFrom-Json
$Values.apiCertificateId = $CertArn.Split("/")[-1]
$Values | ConvertTo-Json | Set-Content -Encoding ascii "$HOME\itinerarywatch-instance.json"
```

Bash:

```bash
jq --arg id "${CERT_ARN##*/}" '.apiCertificateId = $id' "$HOME/itinerarywatch-instance.json" > "$HOME/itinerarywatch-instance.json.new"
mv "$HOME/itinerarywatch-instance.json.new" "$HOME/itinerarywatch-instance.json"
```

**With `apiCertificateId` `null`**, the stack makes the API with no custom domain and its default
endpoint off, so it is deployed and unreachable, and the web app cannot call it. **`null` MUST NOT be
left in an instance that people use.**

## 8. The first deploy, the first sign-in, a first watch and the first scheduled check

### 8.1 Check that everything is in place

**The first deploy MUST NOT start until each of these holds.** PowerShell and bash:

```bash
gh secret list --repo example-owner/ItineraryWatch
gh variable list --repo example-owner/ItineraryWatch
```

- **Expect five secrets**: `AWS_ACCOUNT_ID`, `AWS_DEPLOY_ROLE_ARN`, `CLOUDFLARE_ACCOUNT_ID`,
  `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_WORKERS_TOKEN`; **and one variable**,
  `ITINERARYWATCH_INSTANCE`.
- **Every key of the file holds the instance's own value**, none the example's (section 3.2), and
  `apiCertificateId` is the issued certificate's id.
- **The file passes the CDK app's checks**, the same ones synthesis runs on the variable. From
  `infra/`, PowerShell:

  ```powershell
  $env:ITINERARYWATCH_INSTANCE = Get-Content -Raw "$HOME\itinerarywatch-instance.json"
  uv run --locked python -c "from itinerarywatch_infra.config import instance_from_environment; instance_from_environment(); print('The values pass the checks.')"
  ```

  Bash:

  ```bash
  ITINERARYWATCH_INSTANCE="$(cat "$HOME/itinerarywatch-instance.json")" uv run --locked python -c "from itinerarywatch_infra.config import instance_from_environment; instance_from_environment(); print('The values pass the checks.')"
  ```

  **Expect `The values pass the checks.`**; an `InstanceError` names the key at fault. It makes no
  AWS call. The web build checks its four values again in the deploy.
- **The account's three prerequisites hold**: a Lambda concurrency limit of at least 108 (section
  1.2, step 4), API Gateway's service-linked role (section 2.10), and the deploy role's subject equal
  to GitHub's, case for case (section 3.1).

### 8.2 The instance's privacy page

**`web/src/pages/Privacy.svelte` is the upstream instance's privacy policy**, approved by that
instance's owner for that instance alone (D132, D134). It names that instance's domain, its region,
its operator's services and its contact address. **It is not the new instance's policy, and MUST
NOT be presented as yours**: until the fork replaces it, the page every visitor can open at
`https://example.com/privacy` is another operator's text, which is not true of your instance, and
whose contact reaches that operator, not you.

- **An instance's privacy policy is its own owner's to write**, true of the instance as it is set
  up: its domain, its region, its contact (such as section 4.5's address), and the services it uses
  (AWS, Cloudflare, Clerk, and Google if section 5.3 was done).
  [`web/README.md`](../web/README.md#its-pages) says what the page MUST stay, such as linked from
  every page.
- **It MUST be replaced before anyone but the owner is invited** (section 8.9), and before a Google
  OAuth app is submitted for publishing.
- **How a fork replaces it is not yet settled.** Writing the instance's own text into that file on
  the fork's `main` works, and the push deploys it; but a later merge from upstream MAY then
  conflict, whenever upstream changes the file too, and the fork's version MUST then be kept.

### 8.3 Start the deploy

**`deploy.yml` runs on each push to `main`, and on nothing else.** Commit the instance's own privacy
page to the fork's `main` and push it; or, if it is not written yet, push an empty commit, and the
instance serves the upstream text that section 8.2 describes until it is. PowerShell and bash, from
the clone's root, one folder up from `infra/`, where section 8.1 ends:

```bash
cd ..
```

Then:

```bash
git switch main
git commit --allow-empty -m "Start the first deploy"
git push
```

**Every later push to the fork's `main` deploys too**, such as a merge from upstream.

### 8.4 What the deploy does, and what green looks like

**On the fork's Actions tab, the run of the Deploy workflow for that commit** has two jobs:

1. **`deploy`** reads the instance's region and qualifier, checks that `AWS_DEPLOY_ROLE_ARN` is
   set, assumes the deploy role through GitHub's OIDC, installs the pinned uv, Node, Rust and
   `cargo-lambda`, builds the Rust functions and deploys the `itinerarywatch-app` stack, then
   writes the API's CNAME in Cloudflare. **Expect** the line `The instance's region is
   <region>, and its toolkit stack CDKToolkit-<qualifier>.`, the CDK CLI's list of the stack's
   outputs, and the CNAME step naming the record `api.example.com` as created.
2. **`web`**, only once `deploy` succeeded, builds the web app from the instance's values and
   deploys it to Cloudflare Workers as `itinerarywatch-web`, or as the instance's `webWorkerName`
   when it has one, on the instance's `domain`. **Expect**
   its last line, `The web app was deployed.`

- **Green is both jobs succeeded, with no `::notice::` that a step was skipped.** A notice that the
  CNAME or the web app was skipped names the secret or value that is missing.
- **The first deploy MAY fail creating the checks queue's trigger**, with `The provided execution
  role does not have permissions to call ReceiveMessage on SQS`: IAM had not yet propagated the
  role. **Run the newest deploy run again once**; a second such failure is not propagation.
- **A failure naming `ReservedConcurrentExecutions` and the account's
  `UnreservedConcurrentExecution` below its minimum** means the account's Lambda concurrency is
  still below 108 (section 1.2, step 4): wait until it is raised, then run the newest deploy
  run again.
- **A first deploy that fails leaves the stack `ROLLBACK_COMPLETE`**, which the next run of the
  deploy deletes and makes again by itself. **The data table, `itinerarywatch-data`, MAY survive
  the rollback**, since it is kept on every deletion, and the next run then fails because it
  exists. Check, in section 2.2's window, PowerShell and bash:

  ```bash
  aws dynamodb describe-table --table-name itinerarywatch-data --region "$AWS_REGION" --query Table.TableStatus --output text
  ```

  `ResourceNotFoundException` means there is none: run the newest run again. **`ACTIVE` means it
  survived, and it MUST be deleted only after two checks, and not at all if either fails**, since
  every instance's table has this name and a delete in the wrong account destroys that instance's
  history: **`aws sts get-caller-identity` MUST show the new account's id**, compared by you; and
  **the table MUST hold no item**, which this prints as `0`:

  ```bash
  aws dynamodb scan --table-name itinerarywatch-data --region "$AWS_REGION" --select COUNT --query Count --output text
  ```

  Then delete it with section 9.3's three commands, and run the newest run again.
- **Any other failure**: [`infra/README.md`](../infra/README.md#what-a-failed-deploy-means) says
  what each one means. A fix to the values is made in the file and the variable together, then the
  newest run is run again; only the newest run on `main` MAY be run again.
- **For a minute or two after the API's domain is made, it MAY serve API Gateway's default
  certificate**, and then the instance's (D117).
- **Check the API from your computer** once the name resolves. PowerShell:

  ```powershell
  curl.exe -s -o NUL -w "%{http_code}\n" https://api.example.com/watches
  ```

  Bash:

  ```bash
  curl -s -o /dev/null -w "%{http_code}\n" https://api.example.com/watches
  ```

  In PowerShell, `curl.exe` MUST be named in full: Windows PowerShell 5.1 takes `curl` for its own
  `Invoke-WebRequest`.

  **Expect `401`**: the API answers, and refuses a call with no token.
- **Open `https://example.com/`**: expect the signed-out home page, with "Sign in", and a link to
  the privacy page.

### 8.5 SES's DKIM records

**Do section 6.2 now**, since the deploy has made SES's domain identity.

### 8.6 The first sign-in, and the first admin

1. **Invite yourself**: in Clerk's dashboard, the production instance, Users, then Invite, with the
   address section 6.1 verified. **Expect** an email from Clerk with a link.
2. **Accept it**: the link opens the Account Portal at `accounts.example.com`; sign up with a
   password, and the code Clerk emails. **Expect** to land on `https://example.com/`, signed in,
   with your watches (none yet), "New watch" and "Settings".
3. **Become the first admin**, as section 5.6 says: the public metadata `{"admin": true}`, then sign
   out and sign in once more. **Expect** `https://example.com/admin` to show the admin page; any
   other user, and anyone signed out, gets the one "Not found" page there (D147 1).
4. **Settings MAY store your time zone**, such as `Europe/Lisbon`, which your emails and the web app
   then use (D120 6).

### 8.7 A first watch

1. **On `https://example.com/watches/new`**: a title, and a search URL copied from a supported
   cruise line's own site for at least one line, such as the Celebrity search in
   [`README.md`](../README.md#what-it-does). Save it. **Expect** the watch's page.
2. **A search no watch held before is checked at once** (D113): within minutes, reloading the
   watch's page shows its latest check, the day it was for, when it was read and the count of
   sailings found, or that it could not be read, with the reason. **From 23:40 UTC to midnight a
   new search is not checked at once**, and waits for the next day's scheduled check.

### 8.8 The first scheduled check

**Every day at `checkerScheduleTime` UTC, the dispatcher queues each distinct search the watches
hold, and the checker reads each one** (D66, D117); at 12:00 UTC the notifier's backstop decides any
day the last check did not.

- **The day after the watch is made, after `checkerScheduleTime` UTC**, the watch's page shows a
  latest check for that UTC day, and `/admin` lists the search with its latest check and last
  successful day. **That is the first scheduled check run.**
- **A summary is emailed only on a day a search's results changed** (D7), to the watch's owner; a
  quiet day sends none. **An admin gets an alert when a search fails**, a day's alerts in one email
  (D96, D147 3).
- **`check-run.yml`, `history-show.yml`, `rehearsal-run.yml` and `summary-run.yml` MAY be run by
  hand** from the Actions tab, on `main`; [`infra/README.md`](../infra/README.md) says what each
  does and when each MUST NOT be run.

### 8.9 More users

**For each user invited after you**, in this order:

1. **Verify their address in SES, in lower case**, as section 6.1 does: **from v0.10 ItineraryWatch
   stores a user's address in lower case from their first sign-in** (D200), whatever case Clerk
   gives it in, so the address verified MUST be the lower-case form. Its owner clicks SES's link.
2. **Invite it in Clerk**: Users, then Invite. They sign up with a password, verified by Clerk's
   code, and land on the web app.
3. **Each user sees only their own watches** (D104), and **each person MUST sign in from a browser
   window of their own**, a profile or a private window, so that two sessions do not mix.
   **Chrome's Incognito windows share one session**, so two Incognito windows are one user, not
   two.

## 9. The teardown

**This removes everything sections 1 to 8 made, in an order that leaves nothing able to deploy or
send while it runs.** It MUST be run in order. **The data table's history is deleted with it, and
cannot be brought back.** Run the AWS steps in one window, from the clone's root, after section
2.2's commands, as the new account's administrator. **A window opened since MUST first set
`AWS_PROFILE` to the new account's profile and run section 2.2's commands again**, whose first line
MUST show the new account's id: **every instance's resources have the same names**, so a command
run as another instance's account deletes that instance's. **Before each AWS step, `aws sts
get-caller-identity` SHOULD be run again** and its id compared (E0.9-T05-S01).

### 9.1 Stop the deploys

**On the fork: Settings, then Actions, then General, then Disable actions**, and Save. **Expect** the
Actions tab to say that Actions are disabled, so no push deploys while the rest runs. Or, with the
fork's `owner/name`, which MUST NOT be the upstream's, PowerShell and bash:

```bash
gh api repos/example-owner/ItineraryWatch --jq .fork
```

**Expect `true`**, that it is a fork. **Only then**, PowerShell and bash:

```bash
gh api --method PUT repos/example-owner/ItineraryWatch/actions/permissions -F enabled=false
gh api repos/example-owner/ItineraryWatch/actions/permissions --jq .enabled
```

**Expect `false`.**

### 9.2 Delete the application stack

**This deletes the functions, the schedules, the queues, the API and its domain, SES's domain
identity, the rehearsal's table and the log groups**, through the stack's own CloudFormation role.
PowerShell and bash:

```bash
aws cloudformation delete-stack --stack-name itinerarywatch-app --region "$AWS_REGION"
aws cloudformation wait stack-delete-complete --stack-name itinerarywatch-app --region "$AWS_REGION"
```

- **Expect the wait to return with no output**, which means the stack is gone.
- **If it fails with `DELETE_FAILED`**, the stack's events name the resource. PowerShell and bash:

  ```bash
  aws cloudformation describe-stack-events --stack-name itinerarywatch-app --region "$AWS_REGION" --max-items 20
  ```

  Fix the cause and run both commands again; a resource that still cannot be deleted MAY be left
  out with `--retain-resources <its logical id>` on `delete-stack` and deleted by hand after.
- **The fallback below is no longer needed once the account's `itinerarywatch-cfn-exec-2` holds
  the version with the `EventSourceMappingRead` statement** (D162, card #101), which allows
  `lambda:GetEventSourceMapping` on every resource in the instance's region. **That is so for any
  account whose policy was created, or last updated, from a copy of the file made after card
  #101's merge**, and the next bullet MAY then be skipped. **An account that does not yet hold it
  SHOULD have it applied by "Changing a policy later" before the delete**, and otherwise MUST follow
  the next bullet if the delete fails as it says.
- **`CheckerQueueTrigger…`, an `AWS::Lambda::EventSourceMapping`, fails with `not authorized to
  perform: lambda:GetEventSourceMapping on resource: *`** in an account whose execution policy
  lacks that read (D162; E0.9-T05-S01). Run `delete-stack` again with `--retain-resources`
  and that logical id, then the wait. This then counts the mappings left, PowerShell and bash:

  ```bash
  aws lambda list-event-source-mappings --region "$AWS_REGION" --query "length(EventSourceMappings)"
  ```

  **Expect `0`**: the mapping was deleted, and only CloudFormation's read after it was refused. Any
  other count is a mapping left: once `aws sts get-caller-identity` shows the new account's id,
  delete it with `aws lambda delete-event-source-mapping --uuid <its UUID> --region <region>`.

### 9.3 Delete the data table

**`itinerarywatch-data` is kept when its stack is deleted**, with deletion protection on, so that no
change to the stack can lose the history. PowerShell and bash:

```bash
aws dynamodb update-table --table-name itinerarywatch-data --no-deletion-protection-enabled --region "$AWS_REGION" --query "TableDescription.DeletionProtectionEnabled"
aws dynamodb delete-table --table-name itinerarywatch-data --region "$AWS_REGION" --query "TableDescription.TableStatus"
aws dynamodb wait table-not-exists --table-name itinerarywatch-data --region "$AWS_REGION"
```

**Expect `false`, then `"DELETING"`, then the wait returning with no output.** `aws dynamodb
list-tables --region "$AWS_REGION"` then lists no `itinerarywatch-` table.

### 9.4 Delete the certificate and the verified addresses

**The certificate can be deleted only once the API's domain is gone**, which section 9.2 did.
PowerShell and bash, with the instance's `apiDomainName`:

```bash
aws acm list-certificates --region "$AWS_REGION" --query "CertificateSummaryList[?DomainName=='api.example.com'].CertificateArn" --output text
```

**Expect one ARN**. Delete it, with that ARN in place of `<the ARN>`; it prints nothing.
PowerShell and bash:

```bash
aws acm delete-certificate --certificate-arn <the ARN> --region "$AWS_REGION"
```

**Then each address section 6.1 or 8.9 verified**: list them, then delete each, with the address in
place of `<address>`. PowerShell and bash:

```bash
aws sesv2 list-email-identities --region "$AWS_REGION" --query "EmailIdentities[].IdentityName" --output text
aws sesv2 delete-email-identity --email-identity <address> --region "$AWS_REGION"
```

**Expect the list to end empty**: the domain's identity went with the stack.

### 9.5 Delete the deploy-role stack

PowerShell and bash:

```bash
aws cloudformation delete-stack --stack-name itinerarywatch-deploy-role --region "$AWS_REGION"
aws cloudformation wait stack-delete-complete --stack-name itinerarywatch-deploy-role --region "$AWS_REGION"
```

**Expect the wait to return with no output.** It deletes `itinerarywatch-github-deploy` and the
GitHub OIDC provider it made; a provider step 2.3 found is not the stack's, and stays. **It MUST be
deleted before the toolkit stack**, whose CloudFormation role deletes it.

### 9.6 Delete the bootstrap

PowerShell:

```powershell
aws cloudformation delete-stack --stack-name "CDKToolkit-$Qualifier" --region $Region
aws cloudformation wait stack-delete-complete --stack-name "CDKToolkit-$Qualifier" --region $Region
aws s3api list-buckets --query "Buckets[?starts_with(Name, 'cdk-$Qualifier-')].Name" --output text
aws ecr describe-repositories --region $Region --query "repositories[?starts_with(repositoryName, 'cdk-$Qualifier-')].repositoryName" --output text
```

Bash:

```bash
aws cloudformation delete-stack --stack-name "CDKToolkit-${QUALIFIER}" --region "$REGION"
aws cloudformation wait stack-delete-complete --stack-name "CDKToolkit-${QUALIFIER}" --region "$REGION"
aws s3api list-buckets --query "Buckets[?starts_with(Name, 'cdk-${QUALIFIER}-')].Name" --output text
aws ecr describe-repositories --region "$REGION" --query "repositories[?starts_with(repositoryName, 'cdk-${QUALIFIER}-')].repositoryName" --output text
```

- **Expect the wait to return with no output.**
- **The last two lines list what the bootstrap left behind**, which CDK keeps when its stack is
  deleted. **A bucket listed**, `cdk-<qualifier>-assets-<account>-<region>`, is versioned: in S3's
  console, signed in to the new account, select it, then Empty, and confirm; then Delete, and
  confirm. Or, from the command line, which needs no console sign-in to the member account: it
  removes every version, then the bucket, **only when the bucket's name is exactly the one this
  account's bootstrap made**, `cdk-<qualifier>-assets-<account>-<region>`, and its last line MUST
  print `0`. PowerShell:

  ```powershell
  $Bucket = aws s3api list-buckets --query "Buckets[?starts_with(Name, 'cdk-$Qualifier-assets-')].Name | [0]" --output text
  if ($Bucket -ceq "cdk-$Qualifier-assets-$AccountId-$Region") {
    do {
      $Page = aws s3api list-object-versions --bucket $Bucket --max-items 500 --output json | ConvertFrom-Json
      $Objects = @(@($Page.Versions) + @($Page.DeleteMarkers) | Where-Object { $_ } | ForEach-Object { @{ Key = $_.Key; VersionId = $_.VersionId } })
      if ($Objects.Count -gt 0) {
        @{ Objects = $Objects; Quiet = $true } | ConvertTo-Json -Depth 3 -Compress | Set-Content -Encoding ascii iw-delete.json
        aws s3api delete-objects --bucket $Bucket --delete file://iw-delete.json
      }
    } while ($Objects.Count -gt 0)
    Remove-Item iw-delete.json -ErrorAction SilentlyContinue
    aws s3api delete-bucket --bucket $Bucket
  }
  aws s3api list-buckets --query "length(Buckets[?starts_with(Name, 'cdk-$Qualifier-')])"
  ```

  **The bucket's name MUST be read with `--output text`, as here**: PowerShell 7's
  `ConvertFrom-Json` returns a list of one as its one string, which `[0]` cuts to one character.
  Bash:

  ```bash
  BUCKET=$(aws s3api list-buckets --query "Buckets[?starts_with(Name, 'cdk-${QUALIFIER}-assets-')].Name | [0]" --output text)
  if [ "$BUCKET" = "cdk-${QUALIFIER}-assets-${ACCOUNT_ID}-${REGION}" ]; then
    while :; do
      OBJECTS=$(aws s3api list-object-versions --bucket "$BUCKET" --max-items 500 --output json | jq -c '{Objects: [(.Versions // [])[], (.DeleteMarkers // [])[] | {Key, VersionId}], Quiet: true}')
      [ "$(jq '.Objects | length' <<<"$OBJECTS")" -eq 0 ] && break
      aws s3api delete-objects --bucket "$BUCKET" --delete "$OBJECTS"
    done
    aws s3api delete-bucket --bucket "$BUCKET"
  fi
  aws s3api list-buckets --query "length(Buckets[?starts_with(Name, 'cdk-${QUALIFIER}-')])"
  ```

  **A repository listed** is
  deleted with `aws ecr delete-repository --repository-name <its name> --force --region <region>`.
  Run the two lines again: **expect both to print nothing.**

### 9.7 Delete the three policies

**Only once nothing holds them**: the bootstrap's role held the two execution policies, and the
stacks' roles the boundary. PowerShell:

```powershell
foreach ($Name in "itinerarywatch-cfn-exec", "itinerarywatch-cfn-exec-2", "itinerarywatch-boundary") {
  aws iam delete-policy --policy-arn "arn:aws:iam::${AccountId}:policy/$Name"
}
```

Bash:

```bash
for NAME in itinerarywatch-cfn-exec itinerarywatch-cfn-exec-2 itinerarywatch-boundary; do
  aws iam delete-policy --policy-arn "arn:aws:iam::${ACCOUNT_ID}:policy/${NAME}"
done
```

- **Expect no output.** `DeleteConflict` means the policy still has versions other than its default,
  from "Changing a policy later", or is still attached: delete each other version with `aws iam
  delete-policy-version`, or check that sections 9.2, 9.5 and 9.6 finished, then run it again.

### 9.8 Check that nothing is left in AWS

PowerShell and bash:

```bash
aws cloudformation list-stacks --region "$AWS_REGION" --stack-status-filter CREATE_COMPLETE UPDATE_COMPLETE DELETE_FAILED ROLLBACK_COMPLETE UPDATE_ROLLBACK_COMPLETE UPDATE_ROLLBACK_FAILED --query "StackSummaries[].StackName" --output text
aws logs describe-log-groups --region "$AWS_REGION" --log-group-name-prefix /aws/lambda/itinerarywatch- --query "logGroups[].logGroupName" --output text
aws iam list-policies --scope Local --query "Policies[?starts_with(PolicyName, 'itinerarywatch-')].PolicyName" --output text
```

**Expect each to print nothing.** A log group listed, which a function wrote to after its stack's
deletion began, is deleted with `aws logs delete-log-group --log-group-name <its name> --region
"$AWS_REGION"`.

### 9.9 Cloudflare

1. **The Worker**: Workers & Pages, then `itinerarywatch-web`, or the instance's `webWorkerName`
   when it has one, then Settings, then Delete. **Expect**
   it gone from the list, with its custom domain.
2. **The DNS records** this guide added, in the zone's DNS, Records: the `api` CNAME, the
   certificate's validation CNAME, the three SES DKIM CNAMEs, `_dmarc`, Clerk's five CNAMEs, and any
   A, AAAA or CNAME still at the apex. Delete each. **A domain that serves nothing else MAY instead
   lose its whole zone**: the zone's Overview, then Advanced Actions, then Remove from Cloudflare,
   with the account named at the top checked first. **A copy of the zone left in another account**
   (section 1.3, step 4) SHOULD be removed the same way, once its name is checked letter by letter,
   since that account MAY hold another instance's zone.
3. **Email Routing**, if section 4.5 set it up: its rules, then disable it, which removes its
   records.
4. **The two API tokens**: Account settings, then Access management, then Account API tokens, then
   delete each, by name (section 4.3), before the account if it goes too. **Tokens made by this
   guide before 2026-12-16 are under My Profile, then API Tokens instead, and MUST be deleted even
   if the account is**: they are your sign-in's and not the account's, so deleting the account
   leaves them.
5. **The domain**: Domain Registration, then Manage Domains, then the domain, with **auto-renew
   turned off**, so that it lapses at the end of its term. For a domain registered elsewhere, do
   the same at its registrar, or keep it and point its nameservers where you want it served. The
   Cloudflare
   account MAY then be deleted, once nothing else of yours is in it.

### 9.10 Clerk and Google

1. **Clerk**: in the sidebar, Configure, then Settings, then under Application (not Instance),
   Settings; at the page's foot, Danger zone, then Delete application, and confirm. **Check its
   "Created on" date or name first** when the dashboard holds another instance's application.
   **Expect** it gone from the dashboard's list, with its users.
2. **Google**, if section 5.3 was done: delete the OAuth client, or the whole Google Cloud project.

### 9.11 GitHub

**Delete the fork**: its Settings, then General, then Danger Zone, Delete this repository, and
confirm with its name. Its secrets, variable and logs go with it. **Expect** its page to answer 404.

### 9.12 The AWS account

**Close the member account**: in the management account's AWS Organizations console, AWS accounts,
then the account, then Close, and confirm. **Expect** its status to read Suspended or Closed; AWS
deletes what is left in it after its post-closure period. Or from the command line, as the
management account (section 1.2's `<management profile>`), with the member account's id in
`$AccountId` from section 2.2's commands. PowerShell:

```powershell
$env:AWS_PROFILE = "<management profile>"
aws sts get-caller-identity --query Account --output text
aws organizations describe-account --account-id $AccountId --query "Account.[Name,State]" --output text
```

**Expect** the management account's id, then the new account's name and `ACTIVE`. **Only if both are
right**, PowerShell:

```powershell
aws organizations close-account --account-id $AccountId
aws organizations describe-account --account-id $AccountId --query Account.State --output text
```

**Expect** nothing, then `PENDING_CLOSURE`, `SUSPENDED` or `CLOSED`.

### 9.13 Your computer

**Delete what this guide left on your computer**: `itinerarywatch-instance.json` and
`clerk-public-key.pem` in your home folder, step 2.5's scratch folder, the clone, and the AWS CLI's
profile for the closed account. A PowerShell window that no longer holds `$Policies` finds step
2.5's folder by its contents:

```powershell
Get-ChildItem ([System.IO.Path]::GetTempPath()) -Directory | Where-Object { Test-Path (Join-Path $_.FullName "itinerarywatch-boundary.json") } | Remove-Item -Recurse -Force
```

**The CLI has no command to delete a profile**: its `[profile <name>]` block, the header and the
lines under it to the next `[`, is deleted from `~/.aws/config` in an editor, and a `[<name>]` block
from `~/.aws/credentials` if one is there. **Expect** `aws configure list-profiles` not to list it.
