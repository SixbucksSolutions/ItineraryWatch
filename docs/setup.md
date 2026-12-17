# Setting up an instance

RFC 2119 keywords; the capitals are load-bearing.

**This guide sets up a new ItineraryWatch instance with one command**, `uv run itinerarywatch
setup`, and tears it down with another, `uv run itinerarywatch teardown` (D161, D167). The command
runs on your own computer, with your own sign-ins, and does every step a person need not do. **Its
sections MUST be followed in order**: section 1's hand steps come first, then section 2's command;
section 3 says what to do when it stops, section 4 what is left once it is done, and section 5 how
to tear the instance down.

- **The command is proved on Terry's accounts only** (D171): his AWS Organization and a new member
  account of it, his Cloudflare account, his Clerk workspace on a paid plan, and his GitHub
  account. **A fork whose accounts differ MAY need work of its own**: where a provider refuses for
  want of a plan, a quota or an access, the command stops with the provider's own words and the
  step it was on, and has no fallback.
- **It needs Node on your computer** (section 1.1): its `npx` runs the pinned CDK CLI and Clerk's
  pinned CLI.
- **What stays by hand**, and is named where it falls: making the accounts and the domain's zone
  (section 1); signing in to `aws`, `gh` and Clerk, as `npx --yes clerk@4.7.1 auth login` (section
  1.6); making the command's Cloudflare token, then deleting it (sections 1.7 and 5.3); clicking
  SES's verification link (section 3.2); and setting Clerk's redirect fallbacks (section 4.1).
- **`example.com` stands for the instance's domain throughout**, `api.example.com` for its API's
  domain, and `example-owner/ItineraryWatch` for its fork. Put the instance's own in their place.
- **Nothing the command prints or saves MAY be committed, or pasted into an issue, a pull request
  or a message**: account ids, ARNs, tokens and email addresses (D92). The fork is public, so its
  commits and its Actions logs are too.
- **[`docs/setup-by-hand.md`](setup-by-hand.md) is the step-by-step guide the command replaces**,
  kept, since the command's time target was missed in both walks (D161, D216, D231;
  [docs/runs/v0.11-loose-ends.md](runs/v0.11-loose-ends.md)). **[`infra/README.md`](../infra/README.md)
  says why each piece is built as it is**, and its "The setup command (E0.10)" what each stage
  does in detail.

## 1. The hand steps

### 1.1 The tools on your computer

**These MUST be installed before section 2.** The command's `check` stage looks for `aws`, `gh` and
`node`, and stops with exit 3 naming any that is missing.

- **The AWS CLI**, version 2.
- **Node.js** at the version in the repository's `.nvmrc`, with its `npx`.
- **`uv`**, which installs the pinned Python and the command's packages.
- **`git`**, and **the `gh` CLI**.

**Check**, PowerShell and bash:

```bash
aws --version
node --version
gh --version
uv --version
git --version
```

**Expect** each to print its version: `aws-cli/2.` and the rest, and `v` with Node's major version
at least the one in `.nvmrc`.

### 1.2 AWS: a member account of its own

**The instance MUST have an AWS account of its own**: every resource it makes is named with the
fixed prefix `itinerarywatch`, so one account holds at most one instance. The command refuses an
account that already holds another instance's policies, stacks or table (D168).

1. **In the AWS Organizations console of your organization's management account**: AWS accounts,
   then Add an AWS account, then Create an AWS account, with a name and a root email address that
   no other AWS account uses. **Expect** it listed as Active within a few minutes.
2. **Configure an administrator profile for it**, with a name no profile on your computer has yet,
   such as `itinerarywatch-demo`: `aws configure set` changes a profile that exists without asking.
   **Set the four names once, with your own values in their place**, and the commands after them
   paste as they are: `$AwsProfile` is the new profile's name, `$ManagementProfile` a profile whose
   credentials are in the management account, `$NewAccountId` the new account's 12-digit id (the
   Organizations console lists it), and `$AwsRegion` the Region the instance will run in. **Set
   them again in each new terminal**; the commands of this section, of section 1.6 and of section
   4.5 use them. **The examples for `$ManagementProfile` and `$NewAccountId` are not real values,
   and MUST be replaced if the profile goes through `OrganizationAccountAccessRole`, as below.**
   **`$AwsRegion` MUST be the Region you will give as `aws_region` in section 2.1**; `eu-west-1` is
   only an example. `aws configure list-profiles` lists the profiles on your computer; leave out
   the new one, which is listed too if you have run this step before. **If one is left, and its
   credentials are in the management account, it is the management profile.** If several are left,
   or you are not sure, `aws sts get-caller-identity --profile <name> --query Account --output
   text` prints a profile's account: give the one whose account is the management account. If none
   is, configure one first, such as with `aws login --profile <name>`, signed in as an
   administrator there and not as the root user, which cannot assume a role. PowerShell:

   ```powershell
   $AwsProfile = "itinerarywatch-demo"
   $ManagementProfile = "replace-with-management-profile-name"
   $NewAccountId = "replace-with-12-digit-account-id"
   $AwsRegion = "eu-west-1"
   ```

   Bash:

   ```bash
   AwsProfile="itinerarywatch-demo"
   ManagementProfile="replace-with-management-profile-name"
   NewAccountId="replace-with-12-digit-account-id"
   AwsRegion="eu-west-1"
   ```

   Then configure the profile, through IAM Identity Center, or through the
   `OrganizationAccountAccessRole` that Organizations makes in the new account, PowerShell and
   bash:

   ```bash
   aws configure set role_arn "arn:aws:iam::${NewAccountId}:role/OrganizationAccountAccessRole" --profile $AwsProfile
   aws configure set source_profile $ManagementProfile --profile $AwsProfile
   aws configure set region $AwsRegion --profile $AwsProfile
   ```

   **The command uses the profile from `--aws-profile`, else `aws_profile` in the values file,
   else the one the saved file holds (section 2.5), else `AWS_PROFILE`**, else boto3's default.
   Set one of them to it. **Once a run has saved a profile, changing `AWS_PROFILE` alone does not
   change it**: give `--aws-profile`.
3. **Check it**, with the names of step 2 set, PowerShell and bash:

   ```bash
   aws sts get-caller-identity --profile $AwsProfile --query Account --output text
   ```

   **Expect** the new account's 12-digit id. The command's first run records it in the saved file
   (section 2.5), and every later run, the teardown included, MUST refuse any other account.
4. **Check the account's Lambda concurrency, and ask for more now if it is low.** The stack
   reserves concurrency for four functions, and Lambda keeps 100 unreserved, so **an account whose
   limit is below 108 fails the first deploy**. A new account's limit MAY be as low as 10, and a
   raise MAY take hours. PowerShell and bash:

   ```bash
   aws lambda get-account-settings --profile $AwsProfile --region $AwsRegion --query AccountLimit.ConcurrentExecutions
   ```

   **Expect a number of at least 108.** If it prints less, ask for 1,000 now, PowerShell and bash:

   ```bash
   aws service-quotas request-service-quota-increase --service-code lambda --quota-code L-B99A9384 --desired-value 1000 --profile $AwsProfile --region $AwsRegion
   ```

   **The command checks it too**, and stops every `setup` with exit 5 and this request until the
   limit is at least 108 (section 3.2).

**A standalone AWS account MAY be used instead of a member account**, but the command is proved
with a member account only (D171).

### 1.3 Cloudflare: an account and the domain

1. **A Cloudflare account**, on its Free plan, at <https://dash.cloudflare.com/sign-up>. **Its name
   MUST NOT hold an email address**, which Cloudflare gives a new account by default: a message from
   Cloudflare's API could print it into the fork's public deploy log
   ([`web/README.md`](../web/README.md#how-it-deploys)). Rename it in Manage Account, then General,
   then Account details, if it does.
2. **The domain, as a zone in that account.** Register it with Cloudflare Registrar (Domain
   Registration, then Register Domains), which makes the zone; or add a domain registered elsewhere
   as a zone (Add a domain, then the Free plan), **turn DNSSEC off at its registrar if it is on,
   and change its nameservers there to the two Cloudflare names shown**. **Expect** the zone to show
   Active, usually within minutes and at most a day.
3. **The zone MUST be in the account the command's token is made in** (section 1.7): the command
   sees that one account only (D220), and stops with exit 3 when it holds no zone of the domain. It
   cannot see a copy of the zone left in another account, so a zone moved from one SHOULD be deleted
   there once it is Active here.
4. **The apex MUST hold no A, AAAA or CNAME record**: the web app's Worker takes the domain itself
   as its custom domain, and the deploy replaces such a record with no prompt
   ([`web/README.md`](../web/README.md#a-record-already-at-the-zones-apex)). In the zone, DNS, then
   Records: **expect no record of those types named `example.com`**; delete any, such as a parking
   record. MX and TXT records there are not affected.
5. **One Cloudflare account MAY hold more than one instance, each with a Worker name of its own**
   (D169), its `web_worker_name` (section 2.1); the default is `itinerarywatch-web`. The command
   refuses, with exit 3, a Worker of that name that is not this instance's.

### 1.4 Clerk: an account

**Make a Clerk account** at <https://dashboard.clerk.com/sign-up>, or use the workspace you have.
**The command makes the instance's own Clerk application**, named `ItineraryWatch example.com`,
and its production instance on the domain (D114, D180): **each instance MUST have a new
application of its own**, never one another instance uses.

- **The command is proved on a workspace on a paid plan** (D170). **Whether Clerk's free plan,
  Hobby, allows invite-only sign-up is not proved**; if it does not, Pro is the fallback, and an
  instance MUST NOT run with open sign-up instead.
- **Clerk's Platform API, which its CLI calls, is in private beta** (D165): if it refuses the
  workspace, the command stops with exit 6 and Clerk's words.
- **More than one application named `ItineraryWatch example.com` stops the command with exit 3**:
  rename all but one in Clerk's dashboard.

**Expect** to reach Clerk's dashboard, at <https://dashboard.clerk.com>, signed in to the workspace
the instance's application will be made in.

### 1.5 GitHub: an account and the fork

1. **Fork the upstream repository, `SixbucksSolutions/ItineraryWatch`**, into the account or
   organization that will own the instance, and clone it, PowerShell and bash. **Run these
   commands from a folder that holds no folder named `ItineraryWatch`**, since the clone makes one
   there:

   ```bash
   gh repo fork SixbucksSolutions/ItineraryWatch --clone
   cd ItineraryWatch
   gh repo set-default example-owner/ItineraryWatch
   ```

   **Expect** a new public repository, `example-owner/ItineraryWatch`, a clone of it whose `origin`
   is the fork, and `gh` saying the fork is the default repository. Add `--org <organization>` to
   fork into an organization. **The command reads the fork from the clone's `origin`**, and
   refuses with exit 3 an `origin` that is the upstream or is not a fork.
2. **The fork's `main` MUST hold the `deploy.yml` that has `workflow_dispatch`**, or the command's
   dispatch of the first deploy is refused with HTTP 422: a fork made from the upstream as it is
   now has it. **Check**, from the clone, PowerShell and bash:

   ```bash
   git grep -c "workflow_dispatch:" origin/main -- .github/workflows/deploy.yml
   ```

   **Expect** `origin/main:.github/workflows/deploy.yml:1`. If it prints nothing, bring the fork's
   `main` up to date with the upstream first, such as with "Sync fork" on the fork's page.
3. **Click the button on the fork's Actions tab**, "I understand my workflows, go ahead and enable
   them": GitHub lists a fork's workflows only once it is clicked. The command switches the
   workflows on itself, but stops with exit 5 and says to click it when GitHub lists no
   `deploy.yml` yet (section 3.2).

### 1.6 The sign-ins

**The command uses the sign-ins you hold**, and never asks for a password or a key:

1. **AWS**: the profile of section 1.2, signed in, such as with `aws sso login --profile
   $AwsProfile` for IAM Identity Center, or with `aws login --profile $ManagementProfile` for the
   `source_profile` of a profile that assumes a role, with section 1.2's names set. Section 1.2's
   step 3 is the check.
2. **GitHub**: `gh auth login`, as the fork's owner or an administrator of it, with the `repo`
   scope. **Check**, PowerShell and bash:

   ```bash
   gh auth status
   ```

   **Expect** it to say you are logged in, with `repo` among the token's scopes. If `repo` is
   missing, `gh auth refresh --scopes repo` adds it.
3. **Clerk**: its CLI, pinned at the version the command runs (D182), PowerShell and bash:

   ```bash
   npx --yes clerk@4.7.1 auth login
   ```

   **Expect** a browser window to sign in to Clerk; the CLI keeps the sign-in in your operating
   system's keyring, so it holds across runs. **If the CLI is already signed in, it asks first**,
   `You're already logged in as <address>. Re-authenticate?`, by its source at 4.7.1
   (<https://github.com/clerk/cli/blob/v4.7.1/packages/cli-core/src/commands/auth/login.ts>, read
   2026-12-16). **Answer No to keep that sign-in**, as v0.10's walk did, if the address is the right
   one; Yes signs in anew in the browser. The command's `check` stage is its check: a CLI not signed
   in, or whose sign-in expired, stops it with exit 5 and this line.

### 1.7 The Cloudflare token

**The command needs one Cloudflare token, which you make by hand: an Account API token of the
instance's own account, holding one permission, Account API Tokens, Edit** (D168, D220). With it,
the command mints the narrow tokens it and the deploy need, each owned by the account and limited to
it or to the instance's zone, and puts the deploy's two into the fork's secrets, so that no token's
value is ever shown.

1. **Make it**, in Cloudflare's dashboard, with the instance's account (section 1.3) selected:
   - **Go to Account settings, then Access management, then Account API tokens**, as Terry saw it on
     2026-12-16. Cloudflare's own page gives Manage account, then Account API tokens
     (<https://developers.cloudflare.com/fundamentals/api/get-started/account-owned-tokens/>, read
     2026-12-16). **My Profile, then API Tokens is the wrong page**: its tokens are yours and not
     the account's, and the command refuses them.
   - **Create token, then Start from scratch**, with the scope Entire Account and **one permission,
     Account API Tokens, Edit**. **Cloudflare lists that permission under Account & Billing**
     (seen in v0.11's second walk, 2026-12-17). No other permission is needed.
   - **Set an expiry**, under Token expiration: it SHOULD be the shortest that covers the setup,
     such as 7 days or a custom time, so that a token you forget to delete still ends.
   - **Review token. Expect** one permission, which this page names `Account API Tokens Write`. Then
     Create token. **Expect** its value, shown once.
   - **You need the right to make it**: Cloudflare's page says that making an Account API token
     takes "API Token Provisioning capabilities or Super Administrator status" in the account, and
     that a member may grant only what they hold themselves.
   - **An earlier token made as above MAY be rolled in the dashboard instead of made anew**, where
     its expiry still covers the run: a roll gives it a new value, and Cloudflare stops the old
     value working (the probe saw the old one refused 5 seconds later,
     [`docs/research/cloudflare-tokens.md`](research/cloudflare-tokens.md)). v0.10's walk found
     rolling quicker than deleting the token and making another. Find it in the same Account API
     tokens list as above.
2. **Give it to the command in the environment variable `ITINERARYWATCH_CLOUDFLARE_TOKEN`, or at
   the command's hidden prompt**, `Cloudflare token (an Account API token holding only Account API
   Tokens, Edit):`, which it shows when the variable is not set. **It MUST NOT be given as a flag or
   written into the values file** (D168, D175), and it MUST NOT be kept anywhere else: the command
   holds it in memory only. To set the variable without echoing it, PowerShell:

   ```powershell
   $env:ITINERARYWATCH_CLOUDFLARE_TOKEN = Read-Host -MaskInput "Token"
   ```

   **Windows PowerShell 5.1 has no `-MaskInput`**: there, leave the variable unset and use the
   command's hidden prompt.

   Bash:

   ```bash
   read -rsp "Token: " ITINERARYWATCH_CLOUDFLARE_TOKEN && export ITINERARYWATCH_CLOUDFLARE_TOKEN
   ```

3. **Check**: the command checks the token before it uses it for anything else, in every run that
   needs it, and stops at a wrong one (D221, D223, D224). **The teardown's first step, `check`,
   asks for the token and checks it before it deletes anything** (section 5.1):

   | The token | The command stops with |
   | --- | --- |
   | Is not accepted at all (HTTP 401), such as one mistyped, rolled, deleted or expired | Exit 3, with Cloudflare's words |
   | Sees no account, or more than one | Exit 3, saying how many |
   | Sees one account and does not verify as that account's own | Exit 3, with Cloudflare's words |
   | Verifies as not active | Exit 3, with the status Cloudflare gives |
   | Belongs to another Cloudflare account than the one the saved file records (section 2.5) | Exit 3 |
   | Is refused in any other way when the command lists its accounts | Exit 6, with Cloudflare's words. **Cloudflare does not document which permission that call takes**, so the refusal does not by itself show the token to be wrong |

   Each message but the last case's says to make the token again, and where; the last says which
   token the command expects. **A token made under My Profile, such as one from the "Create
   additional tokens" template, is refused too**, in whichever of these ways Cloudflare answers it.
   **`status` stops at none of these**: it gives the same words, with the `check` stage `not done`
   and the `cloudflare` stage `unknown`, and ends with exit 0.
4. **Once the whole setup is done, you MUST delete it**, where you made it: while it lives, whoever
   holds it can make a token with other permissions in the account, ones it does not hold itself
   ([`docs/research/cloudflare-tokens.md`](research/cloudflare-tokens.md)). The command says so when
   its `cloudflare` stage is done. **The teardown needs one again** (section 5.1), made the same
   way and deleted after it, **except that a teardown which keeps the data table needs the token
   again for the `--delete-data` run** (section 5.2): keep it, or roll it, until that run is done.

### 1.8 What each account costs

**AWS's figures are estimates**: an instance used by a family checks a few searches a day and serves
a handful of visits a month (D83), and its AWS cost is expected to stay within cents a month, much
of it inside the free tiers. [`docs/setup-by-hand.md`](setup-by-hand.md#16-what-each-account-costs)
gives each service's price and its source.

| Account | Plan | What it costs | Source |
| --- | --- | --- | --- |
| AWS | Pay as you go | An estimate of well under $1 a month at a family's use | <https://aws.amazon.com/lambda/pricing/> and the other services' pages |
| Cloudflare | Free | $0 a month for the zone, its DNS and the web app's Worker, whose static assets are served free | <https://www.cloudflare.com/plans/network-cdn/>, <https://developers.cloudflare.com/workers/platform/pricing/> |
| The domain | Cloudflare Registrar, at cost | About $10 a year, by its top-level domain | <https://www.cloudflare.com/plans/network-cdn/> |
| Clerk | Hobby, or Pro | Hobby is $0; Pro is $25 a month, or $20 a month billed annually (section 1.4) | <https://clerk.com/pricing> |
| GitHub | Free | $0; Actions minutes are free for public repositories, as the fork is | <https://github.com/pricing> |
| Google Cloud | Optional | Only for Google sign-in (section 4.6); not priced here | |

**Prices are the providers' as read on 2026-12-07, and change.** **The time the command aims at is
under 30 minutes of yours for the setup and 10 for the teardown** (D170), with the command, not
you, waiting on DNS, the certificates and Clerk. **The two walks took** 47.8 and 33.3 minutes of
Terry's active time for the setup, and 8.5 (11.4 with a look at the token list) and 7.7 for the
teardown ([v0.10](runs/v0.10-setup-in-one-command.md), [v0.11](runs/v0.11-loose-ends.md)).

## 2. The command

### 2.1 The values file

**An instance is set up from a few values**, from flags, from a JSON file given with `--values`,
or both (D167). Print a file to fill in, from `infra/` of the clone, PowerShell and bash:

```bash
cd infra
uv run itinerarywatch values --skeleton
```

**Expect** this, which you save outside the clone, such as `~/itinerarywatch-values.json`, with
the three required values filled in:

```json
{
  "domain": "<required>",
  "admin_email": "<required>",
  "aws_region": "<required>",
  "api_subdomain": "api",
  "sender_name": "summaries",
  "check_time": "09:00",
  "bootstrap_qualifier": "iwatch",
  "web_worker_name": "itinerarywatch-web",
  "aws_profile": null
}
```

| Key | Flag | Required | Default | Holds |
| --- | --- | --- | --- | --- |
| `domain` | `--domain` | Yes | | The domain the web app is served at, a zone of section 1.3 |
| `admin_email` | `--admin-email` | Yes | | The first admin's address, lower-cased (D164): the one SES verifies and Clerk invites as an admin. **It is not locked, and changing it is safe**: see the note below the table |
| `aws_region` | `--aws-region` | Yes | | The AWS Region the instance runs in, such as `eu-west-1` |
| `api_subdomain` | `--api-subdomain` | No | `api` | The API's subdomain of the domain |
| `sender_name` | `--sender-name` | No | `summaries` | The local part of the address the summaries come from, at the domain; it needs no mailbox |
| `check_time` | `--check-time` | No | `09:00` | The daily check's time, `HH:MM` in UTC, 11:45 at the latest |
| `bootstrap_qualifier` | `--bootstrap-qualifier` | No | `iwatch` | The CDK bootstrap's qualifier |
| `web_worker_name` | `--web-worker-name` | No | `itinerarywatch-web` | The web app's Worker's name (section 1.3) |
| `aws_profile` | `--aws-profile` | No | The saved file's, else `AWS_PROFILE`, else boto3's own | The AWS profile the command uses (section 1.2); not a value of the instance |

- **A value comes from its flag, else the `--values` file, else the saved file (section 2.5), else
  its default.** `domain` MUST come from a flag or the `--values` file, since it names the saved
  file.
- **No credential MAY be a value** (D168): the Cloudflare token is given as section 1.7 says.
- **The command derives every other value of the instance** (D167): the zone's id, the fork's
  keys, the certificate's id and Clerk's four values, into the 17 keys and `webWorkerName` of the
  fork's variable `ITINERARYWATCH_INSTANCE` (D177), which no one edits by hand
  ([`infra/README.md`](../infra/README.md#the-instances-values) says what each holds).
- **`domain`, `aws_region`, `bootstrap_qualifier`, `api_subdomain` and `web_worker_name` are
  locked once a stage has used them** (D175): a run that changes one stops with exit 3 and names
  it. **Changing one is `teardown` with the value it was set up with, then `setup` with the new**,
  and the message gives both commands whole, to paste. For an `aws_region` set up as `eu-west-1`
  and now `eu-west-2`, they are `uv run itinerarywatch teardown --domain example.com --aws-region
  eu-west-1` and `uv run itinerarywatch setup --domain example.com --aws-region eu-west-2`: a flag
  beats the `--values` file, so the teardown uses the old value even where the file holds the new,
  and the saved file gives the rest.
- **`admin_email` is not locked, and changing it later has a defined result** (E0.11-T01-S02,
  D223): `setup` makes the new address an SES identity, which you verify as in section 3.2, and
  invites it in Clerk as an admin, or makes its user an admin. **The earlier address stays an admin,
  or keeps its pending invitation, and keeps its SES identity**: the command makes admins and
  identities and removes none, and says so in one line when the lists show it. Take the earlier
  admin's rights away in Clerk's dashboard, the production instance's Users. **The teardown deletes
  every SES identity the command made, the earlier one included.**
- **Check the values** with `uv run itinerarywatch values --values ~/itinerarywatch-values.json`:
  **expect** them as JSON, resolved and checked, the defaults filled in, and the address in lower
  case. A value that is wrong stops it with exit 2, naming its key.

### 2.2 Run it

**From `infra/` of the fork's clone**, with the profile and the token in place (sections 1.6 and
1.7), PowerShell and bash:

```bash
uv run itinerarywatch setup --values ~/itinerarywatch-values.json
```

- **It runs `check`, then the six other stages in order** (section 2.3), printing a line for each
  thing it does and `Stage <name>: done.` for each stage. **Expect its last line to be `Setup is
  done.`**, and the exit code 0.
- **When it stops**, its last lines say why and what to do, and its exit code is one of section
  3.1's. **Do what it says, then run the same command again**: every stage is idempotent, so a run
  again changes nothing that is already right and takes up where the last one stopped.
- **One stage MAY be run alone**, as `uv run itinerarywatch setup <stage> --values <file>`: `check`
  runs first, and a stage that needs an earlier one's record stops with exit 3 and names it.
- **Every command a message suggests is whole**: `uv run itinerarywatch`, the subcommand, `--domain`
  with the instance's domain, and any flag it needs, such as `--delete-data`, so that you can
  paste it as it is printed. **The one thing left for you to add is a new `admin_email` that no run
  has saved yet**: the message says to give `--admin-email`, and does not print the address. Where
  no domain is known, for help and `values --skeleton`, it has none.
- **Every level has its help**: `uv run itinerarywatch --help`, `uv run itinerarywatch setup
  --help`, and a stage's, such as `uv run itinerarywatch setup clerk --help`.

### 2.3 The seven stages

| Stage | What it does | What it MAY ask of you |
| --- | --- | --- |
| `check` | Looks for `aws`, `gh` and `node`, then runs every other stage's own checks: the sign-ins, the Cloudflare token, the AWS account and its Lambda limit, the zone, the fork and the Worker's name. It changes nothing but minting a read-only Cloudflare token for 15 minutes (D181), after deleting each earlier one of its name, each said in a line (below) | Any sign-in, a missing tool, the Lambda limit (section 3.2) |
| `cloudflare` | Finds the zone by name and its account; mints the deploy's two tokens, `itinerarywatch-dns example.com` and `itinerarywatch-workers example.com`, once each, and puts them into the fork's secrets `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_WORKERS_TOKEN`, with `CLOUDFLARE_ACCOUNT_ID` | Deleting the token you made (section 1.7) once the whole setup is done |
| `aws` | Records the account; creates the three scoped policies from `infra/policies/`, rendered for the region and the qualifier; bootstraps the region; deploys the deploy-role stack; makes API Gateway's service-linked role; requests the API's certificate, writes its validation record and waits for it to be issued | Nothing, past the Lambda limit |
| `github` | Switches the fork's Actions and workflows on, makes its OIDC subject the immutable one and checks that it equals the deploy role's, case for case, and sets the secrets `AWS_ACCOUNT_ID` and `AWS_DEPLOY_ROLE_ARN` | The Actions tab's button (section 1.5) |
| `clerk` | Makes or finds the application `ItineraryWatch example.com` and its production instance on the domain; patches its configuration at once (email and password sign-in, invite-only sign-up, the session token's claims, D183); writes Clerk's DNS records; waits up to 20 minutes for its DNS, certificates and mail; records its four values | Its sign-in, "Deploy certificates", and the redirect fallbacks (section 4.1) |
| `ses` | Makes `admin_email`, lower-cased, an SES identity, which SES emails a link to; **a changed `admin_email` is made an identity too, and every one the command made is recorded**, so that the teardown deletes the earlier one as well (section 2.1) | Clicking SES's link (section 3.2) |
| `deploy` | Sets `ITINERARYWATCH_INSTANCE` on the fork, checked as the deploy checks it; starts `deploy.yml` on `main` and watches it, up to 45 minutes; writes SES's three DKIM records, and `_dmarc` if the zone has none, and waits up to 30 minutes for SES; waits for the API to answer 401 and the web app 200; then makes `admin_email` the first admin: **Clerk's lists decide on every run**, never a saved flag alone (D204, D223), so a user holding the address, verified (D225), is made an admin, a pending or accepted invitation is left, and otherwise the address is invited in Clerk with the admin's metadata, which replaces one revoked or expired (D191). It records the address it settled, and says if an earlier admin address keeps its rights (section 2.1) | Setting the redirect fallbacks, then accepting the invitation (sections 4.1 and 4.2) |

**Each earlier token of the domain's own that the command deletes while it makes its own** (its
`itinerarywatch-lookup` and `itinerarywatch-setup` tokens, which `check`, `status` and the DNS
writer make) **is said in a line of its own, before the line that says the new one is made**:
`Deleted an earlier token named itinerarywatch-lookup example.com.` An expired one Cloudflare would
not delete has its own line, and is not said twice. The teardown names the tokens it deletes the
same way (section 5.1).

**Every DNS record the command writes is DNS only and carries the comment `itinerarywatch
example.com`**, and it never changes or deletes a record without that comment (D186). **It prints
no Clerk id and no token** (D184), and prints the account's id and the admin's address only to your
own terminal, where its checks need you to compare them.

### 2.4 `status`, `--dry-run` and `--output json`

- **`uv run itinerarywatch status --values <file>`** runs `check`, then reads every stage and says
  of each `done`, `not done` or `unknown`, with what is left. It changes nothing but `check`'s
  read-only Cloudflare token for 15 minutes (D181), which it makes after deleting each earlier one
  of its name, each said in a line (section 2.3), and saves nothing. **For `deploy` it reads
  Clerk's users and invitations**, and says which is true of the `admin_email` given now: an admin,
  invited with the invitation pending or accepted, a user that is no admin yet, or none of these.
  In the last two it gives the `setup` command to run: `status` itself changes nothing. **A Clerk
  user that holds the address unverified does not count** (D225): the invitation decides, as if no
  user held it, and `status` and `setup` say so in one line, with what to do.
  **An invitation that was revoked or expired is `not done`**, though the saved file says it was
  sent (E0.11-T01-S02). **Where Clerk's list is full**, `deploy` is `done` only on the saved record,
  and says so (section 3.4).
- **`--dry-run`**, on `setup`, `status` or `teardown`, prints what each stage or step would do and
  changes and saves nothing; it calls no provider and mints no token (D176, D181), so it needs no
  sign-in. **Expect its last line to be `Dry run: nothing was changed or saved.`** `status
  --dry-run` reads the saved file only, and names what each stage recorded by its keys, never its
  values.
- **`--output json`** prints one JSON object on standard output, whatever the outcome, with the
  lines a person would have read in its `lines`, for an agent or a script; the exit codes are the
  same. An agent MAY write the values, read the help and read the output, but **running the command
  against an instance stays its owner's**, with the owner's own sign-ins (D116, D167).

### 2.5 The saved file

**Every `setup` and `teardown` run, but a dry run, writes `~/.itinerarywatch/example.com.json`**,
outside the clone; `status`, `values` and any dry run save nothing. It holds the values it was
given, the AWS account's id the first run recorded, and what each stage made that a later stage
or the teardown needs (ids, never a secret).

- **It is yours, and MUST NOT be committed or shared** (D92): it holds the account's id.
- **It MUST be kept until the teardown**: every later run reads it, and the teardown deletes only
  what it records.
- **A run whose domain comes from neither `--domain` nor the `--values` file stops with exit 2**,
  and lists the domains it holds saved files for.
- **A saved file the command did not write stops every run with exit 2**: move it aside, then run
  again with every value.

## 3. What it may stop for

### 3.1 The exit codes

| Exit | Means | What to do |
| --- | --- | --- |
| 0 | Done | Nothing: what was asked is done |
| 1 | An unexpected failure | Read the message; run the command again once. If it fails the same way, it is a fault in the command, to report with the message, its ids and addresses removed |
| 2 | The command line or the values are wrong; nothing was changed | Fix the flag or the value the message names, then run again |
| 3 | A check refused (section 3.4) | Do what the message says, then run again |
| 4 | It waited on the outside world up to its limit (section 3.3) | Run the same command again later; it takes up from there |
| 5 | It waits on you (section 3.2) | Do exactly what the message says, then run again |
| 6 | A provider refused (section 3.5) | Read the provider's words and the step; fix the cause, then run again |

### 3.2 What it waits on you for: exit 5

| The step | What to do |
| --- | --- |
| The account's Lambda concurrency limit is below 108 (`aws`, in every `check`) | Ask for more with the `aws service-quotas request-service-quota-increase` command the message gives (section 1.2, step 4), and wait for AWS to grant it, which MAY take hours |
| Clerk's CLI is not signed in, or its sign-in expired (every `check`, `clerk`, `deploy`, the teardown) | Run `npx --yes clerk@4.7.1 auth login` and sign in in the browser (section 1.6) |
| GitHub lists no `deploy.yml` for the fork (`github`) | Open the fork's Actions tab and click "I understand my workflows, go ahead and enable them" (section 1.5), then run `uv run itinerarywatch setup github --domain example.com` again |
| SES has emailed a verification link to `admin_email` (`ses`) | Open the email and click its link within 24 hours. A link that lapsed is sent again from the identity's page in SES's console, Send verification email |
| Clerk marks DNS records `manual_resolution_required` (`clerk`) | A record already in the zone is in the way: resolve each record the message names in the zone's DNS by hand |
| Clerk's DNS is complete, but its certificates have not started (`clerk`) | In Clerk's dashboard, the production instance's Domains page, choose Deploy certificates if it is offered |
| The session token's claims hold keys besides `email` and `admin` (`clerk`) | Remove the keys the message names in Clerk's dashboard, the production instance's Sessions page, Customize session token; sign-up is already invite-only by then |
| The zone holds a `_dmarc` TXT record that is not a DMARC policy, or more than one DMARC policy (`clerk`, `deploy`) | Keep one record, starting `v=DMARC1`, or remove the one that is not a policy |

**Clerk's redirect fallbacks are not an exit**: the `clerk` stage prints them as a line starting `By
hand:`, and goes on (section 4.1).

### 3.3 What it waits on the world for: exit 4

**Each wait has a limit, and past it the command stops with exit 4 and says on what**: the API's
certificate to be validated, Clerk's domain (20 minutes), the deploy's run (45 minutes, and a run
still going is watched again, never started twice), SES's domain (30 minutes; SES MAY take up to 72
hours), the API's 401 and the web app's 200 (10 minutes each), Clerk's JWKS answering 200, the
bootstrap's stack while it is still in progress, a stack being deleted in the teardown, and a
provider that has not yet listed what it made. **Run the same command again later**.

### 3.4 What a check refuses: exit 3

**The message names what is wrong and what to do.** The ones an owner MAY meet:

- **A tool is missing** (section 1.1).
- **The command is not run from `infra/` of the fork's clone**, or the clone's `origin` is the
  upstream, not a fork, or not the fork the `github` stage recorded.
- **A sign-in fails**: AWS cannot sign in as the profile; `gh` is not signed in, lacks the `repo`
  scope, or is not an administrator of the fork.
- **The AWS account is not the one the saved file records, or holds another instance's resources**
  (section 1.2). Switch the profile with `--aws-profile`, or set the domain up in a new account
  (section 5.4).
- **The CDK CLI acted as another account than the profile's**, because `AWS_ACCESS_KEY_ID`,
  `AWS_SECRET_ACCESS_KEY` or `AWS_SESSION_TOKEN` is exported: unset them.
- **The Cloudflare token is not the one to use** (section 1.7): Cloudflare does not accept it, or it
  sees no account or more than one, is not the account's own, is not active, or is another account's
  than the one the saved file records.
- **The token's account holds no zone of the domain** (section 1.3), two tokens have one of the
  command's names, or a token's name would be over Cloudflare's 120 characters, for a long domain.
- **A Worker of `web_worker_name` is another instance's** (section 1.3): choose another name.
- **A DNS record the command did not write is in the way** of one it needs: remove it, or choose
  another value, such as `api_subdomain`.
- **The deploy role's OIDC subject differs from GitHub's**: run `uv run itinerarywatch setup aws
  --domain example.com` again, which redeploys the role from GitHub's own keys.
- **The fork's `ITINERARYWATCH_INSTANCE` is another domain's, or cannot be read**: the stage never
  replaces it. Run the command from this instance's own fork, or delete the variable by hand, as the
  message says, if it is no other instance's.
- **Clerk**: two or more applications named `ItineraryWatch example.com`; the recorded application
  is gone from the signed-in account; the application's production instance is on another domain,
  for which a new application is needed (section 1.4); or its production instance holds 500 users or
  invitations or more, too many to look for the admin's address in (section 1.4), and the saved file
  does not say the command settled this `admin_email`: **the saved flag speaks only for the
  address it was recorded with** (D223), so a changed `admin_email` is refused until the list is
  below 500.
- **A locked value changed** (section 2.1).

### 3.5 What a provider refuses: exit 6

**The message holds the provider's own words and the step** (D171), with nothing the command adds
to get round it. The ones with a known cause:

- **The deploy's run failed**: the message names its failed job and step.
  [`infra/README.md`](../infra/README.md#what-a-failed-deploy-means) says what each failure means.
  **The first deploy MAY fail creating the checks queue's trigger**, while IAM propagates its role:
  run the command again once.
- **SES's DKIM status is `FAILED`**: a DKIM record is wrong or proxied, or SES stopped looking 72
  hours after the identity was made because the records came later. In the zone's DNS, **check
  that the three `_domainkey` CNAMEs are DNS only, the grey cloud, and name the targets the stack
  `itinerarywatch-app`'s `DkimRecord` outputs give**, and fix any that is not; if they are right,
  restart the domain's DKIM verification from its identity's page in SES's console. Then run the
  command again.
- **The API's certificate failed validation**: a run again requests a new one, and the old one is
  named for you to delete.
- **Clerk refuses for want of a plan or an access** (section 1.4), or the domain's certificates
  failed.

## 4. Once the command is done

### 4.1 Clerk's redirect fallbacks

**The `clerk` stage prints this, and it MUST be done by hand** (D180): Clerk's configuration has no
field for it. In Clerk's dashboard, the production instance's Customization, then Account Portal,
Redirects tab, **set the three fallbacks, after sign-up, after sign-in and after a logo click, each
to `example.com/`**. **Each box already shows `https://` in front, and refuses an address that
starts with it**, with Clerk's words, for the first: "Please enter the After sign-up fallback
without 'https://' at the beginning" (seen 2026-12-17). **Expect** each to show
`https://example.com/` once saved. **It MUST be done before section 4.2**: the invitation opens
Clerk's own sign-up page, and the fallback after sign-up is what brings you from there to the web
app (D204).

### 4.2 The first sign-in

**Section 4.1 MUST be done first**: you sign up on Clerk's own page, and without the fallback after
sign-up Clerk does not bring you from there to the web app.

1. **Accept the invitation** Clerk emailed to `admin_email`: it opens the Account Portal's sign-up
   page at `accounts.example.com`, with the address already verified; sign up with a password, and
   the code Clerk emails if it asks for one. **Expect** to land on `https://example.com/`, signed
   in, with "New watch" and "Settings". **If the invitation expired**, which it does after a month,
   **or was revoked**, run `setup` again (section 2.2): the command sends a new one, and `status`
   says `deploy` is not done until it does. **The command sends none while one is pending**: if a
   pending one's email never came, or its link does not open the sign-up page, revoke it in Clerk's
   dashboard, the production instance's Users, Invitations, then run `setup` again.
2. **Expect `https://example.com/admin` to show the admin page**: the invitation carried the public
   metadata `{"admin": true}` (D165). Anyone else, and anyone signed out, gets "Not found" there.
3. **If Clerk already held a user with the address, verified**, the command marked that user an
   admin instead (D191): sign out of the web app and sign in again, and the token carries it within
   about a minute. **A user that holds the address unverified is not marked** (D225): the
   address is invited, unless an invitation is already pending or accepted, and the command says so
   in one line. If that user is yours, verify the address on it, then run `setup` again, which marks
   it an admin.
   **If `status` says the invitation was accepted but no user holds the address**, the admin's user
   was deleted or changed its address, and the command sends no other invitation (D223): invite
   the address in Clerk's dashboard, the production instance's Users, then Invite, sign up, and run
   `setup` again, which marks that user an admin.
4. **Settings MAY store your time zone**, which your emails and the web app then use.

### 4.3 The instance's privacy page

**`web/src/pages/Privacy.svelte` is the upstream instance's privacy policy**, approved by its owner
for that instance alone (D132, D134), and names its domain, region, services and contact. **A fork
MAY serve it while its owner is its only user, and MUST replace it with its own before anyone else
is invited, and before a Google OAuth app is submitted for publishing** (D158). Write the
instance's own text into that file on the fork's `main` and push it, which deploys it; keep the
fork's version when a merge from upstream conflicts.
[`web/README.md`](../web/README.md#its-pages) says what the page MUST stay.

### 4.4 A first watch, and the first scheduled check

1. **On `https://example.com/watches/new`**: a title, and a search URL copied from a supported
   cruise line's own site, such as the Celebrity search in
   [`README.md`](../README.md#what-it-does). **Expect**, within minutes, its page to show its
   latest check (D113): a search no watch held before is checked at once, except from 23:40 UTC to
   midnight.
2. **The day after, past `check_time` UTC**, the watch's page and `/admin` show a check for that
   UTC day: **the first scheduled check ran.** A summary is emailed only on a day a search's results
   changed (D7), and an admin gets an alert when a search fails.

### 4.5 More users

**For each user after you**, in this order:

1. **Verify their address in SES, in lower case** (D164, D200): SES's sandbox sends only to
   verified addresses (D96), and **from v0.10 ItineraryWatch stores a user's address in lower case
   from their first sign-in**, whatever case Clerk gives it in, so the address verified MUST be the
   lower-case form. **Set the address once**, with the user's own in its place, and with section
   1.2's `$AwsProfile` and `$AwsRegion` set. PowerShell:

   ```powershell
   $UserAddress = "user@example.com"
   ```

   Bash:

   ```bash
   UserAddress="user@example.com"
   ```

   Then, PowerShell and bash:

   ```bash
   aws sesv2 create-email-identity --email-identity $UserAddress --tags "Key=project,Value=itinerarywatch" --profile $AwsProfile --region $AwsRegion
   ```

   Its owner clicks SES's link. **Check**, PowerShell and bash:

   ```bash
   aws sesv2 get-email-identity --email-identity $UserAddress --profile $AwsProfile --region $AwsRegion --query VerifiedForSendingStatus
   ```

   **Expect** it to print `true`.
2. **Invite it in Clerk**: the production instance, Users, then Invite. They sign up with a
   password and land on the web app.
3. **Each person MUST sign in from a browser window of their own**, a profile or a private window,
   so that two sessions do not mix; Chrome's Incognito windows share one session.

### 4.6 Google sign-in and Email Routing, if wanted

- **Google sign-in is optional**, and the command does not set it up. Clerk's production instance
  MUST use your own Google OAuth client, whose one authorized redirect URI is
  `https://clerk.example.com/v1/oauth_callback`, added in Clerk's SSO connections with its id and
  secret, the secret kept in Clerk only. While Google's app is in Testing, only its test users can
  sign in with Google, and publishing it needs the instance's own privacy page (section 4.3).
  [`docs/setup-by-hand.md`](setup-by-hand.md#53-google-sign-in-if-wanted) gives the steps.
- **Cloudflare Email Routing MAY receive the privacy page's contact address**, such as
  `privacy@example.com`, and forward it to a mailbox you choose: in the zone, Email, then Email
  Routing, then a routing rule. **The destination address MUST NOT be written anywhere in the
  fork.**

## 5. The teardown

### 5.1 Run it

**`teardown` removes what `setup` made, but the fork and the AWS account**, which stay by hand
(section 5.3). **The data table's history is deleted with it only as section 5.2 says, and cannot be
brought back.** Make the command's Cloudflare token again, in the same Cloudflare account (section
1.7), or roll the old one there if its expiry still covers the run, and sign in to `aws`, `gh` and
Clerk (section 1.6).

**First, check that no deploy of the fork is running.** A sync of the fork, such as section 1.5's
"Sync fork", pushes to `main` and starts a deploy; a teardown that runs during one stops at the
application stack with exit 4, or races the deploy. From the clone, PowerShell and bash:

```bash
gh run list --workflow deploy.yml --limit 5 --json "status,conclusion,event,createdAt"
```

**Expect** every run's `status` to be `completed`, or an empty list, `[]`. A run with another
status, such as `queued`, `in_progress` or `waiting`, is a deploy still going: wait until it
finishes, then run the check again. (`gh run list --help` gives the fields and the statuses.)

Then, from `infra/` of the fork's clone, PowerShell and bash:

```bash
uv run itinerarywatch teardown --domain example.com
```

**The other values come from the saved file.** It runs these eleven steps in order, each idempotent
and each after the account guard, which refuses any account but the one the saved file records:

| Step | What it deletes |
| --- | --- |
| `check` | Nothing: the AWS account guard, then the Cloudflare token asked for and verified (section 1.7), so that a wrong token stops the teardown before anything is gone. **It is the teardown's own step**, and not the `check` stage of `setup` (section 2.3) |
| `actions` | Switches the fork's Actions off, so that nothing deploys while the rest runs |
| `app-stack` | The application stack, then the log groups its functions left |
| `data-table` | The data table, as section 5.2 says |
| `certificate-and-address` | The API's certificate, and every address identity the `ses` stage made, the earlier address of a changed `admin_email` included |
| `deploy-role-stack` | The deploy-role stack |
| `bootstrap` | The CDK bootstrap, its bucket emptied |
| `policies` | The three scoped policies; API Gateway's service-linked role stays (section 5.3) |
| `dns-and-worker` | Every DNS record carrying the command's comment, and the instance's Worker |
| `tokens` | The four tokens the command minted for the domain |
| `clerk-application` | The Clerk application the `clerk` stage recorded, with its users |

- **Expect its last line to start `Teardown is done.`**, and to say that the saved file keeps the
  AWS account's id (section 5.4). A step that stops it ends with a code of section 3.1: run the same
  command again, and it takes up from there; what you already deleted by hand counts as done
  (D195).
- **With no AWS account in the saved file, it refuses whole, with exit 3**, and deletes nothing
  (D192): anything the `cloudflare` stage made before the `aws` stage recorded the account is
  deleted by hand (section 5.3).
- **The Cloudflare token is asked for first, by `check`**, at the hidden prompt or in
  `ITINERARYWATCH_CLOUDFLARE_TOKEN` (section 1.7), and verified there: **a wrong one stops the
  teardown with nothing deleted or switched off**, in any of the ways section 1.7's table gives, and
  with the exit code given there. **Where the saved file records no Cloudflare account**, as after a
  complete teardown, there is none to compare the token's with, and the step says so. The later
  steps use that one token and do not ask again. **A teardown refused for want of a recorded AWS
  account asks for none.**
- **The `tokens` step ends with what to do with the token you made**: delete it (section 5.3). **If
  the `data-table` step kept the table in this run, it says instead, in one line, to keep that token,
  or roll it, until the `--delete-data` run is done** (section 5.2), since that run asks for one
  again, **and then to delete it**. `--dry-run` cannot know the table's items, and gives both.
- **It names every token it deletes**: each of the domain's four, and the Workers token it deletes
  because it is not active. An earlier token of the command's own that it deletes while it makes
  another is named in a line too (section 2.3).
- **`--dry-run` prints each step's plan**, and changes nothing; it asks for no token.

### 5.2 The data table and `--delete-data`

**The table `itinerarywatch-data` holds the instance's history** (D190):

- **A table that holds no item is deleted.**
- **A table that holds items is kept as it is**, its deletion protection on; the teardown runs every
  other step, then ends with exit 3, naming the table and the flag.
- **`uv run itinerarywatch teardown --domain example.com --delete-data` deletes it whatever it
  holds**, and its history with it, which cannot be undone. **Run after a teardown that kept the
  table, it is a teardown like any other, and asks for the Cloudflare token again** (section 1.7):
  **keep the token you made for the first run, or roll it, until this run is done**, then delete it
  (section 5.3). The first run's `tokens` step says so.
- **Deleting the table leaves one DynamoDB backup of type `SYSTEM`, which the command does not
  delete.** The table has point-in-time recovery on, and AWS's page says: "When you delete a
  table that has point-in-time recovery enabled, DynamoDB automatically creates a backup snapshot
  called a system backup and retains it for 35 days (at no additional cost)", and that the backup
  can restore the deleted table to the state it was in before deletion
  (<https://docs.aws.amazon.com/amazondynamodb/latest/developerguide/PointInTimeRecovery_Howitworks.html>);
  the API reference's `BackupType` says the same of a `SYSTEM` backup
  (<https://docs.aws.amazon.com/amazondynamodb/latest/APIReference/API_BackupSummary.html>). Both
  pages were read on 2026-12-16. **Nothing is for you to do**: the backup is kept for those 35
  days and costs nothing, by AWS's page; a table deleted by hand leaves the same one.

### 5.3 What stays by hand

**Once the teardown is done**, these are yours:

1. **Delete the Cloudflare token you made for the teardown**: Account settings, then Access
   management, then Account API tokens (section 1.7). The teardown's `tokens` step says so. **Where
   the teardown kept the data table, this waits until the `--delete-data` run is done** (section
   5.2), which asks for the token again. Delete it before the Cloudflare account, if that goes too.
2. **Delete what the teardown left in Cloudflare and said so**: an `api` record it left unmarked
   because it carried a comment of your own (D196), which the deploy named in a notice; the Worker,
   in Workers & Pages, when the teardown skipped it because the zone and its token were gone; and
   the tokens named `itinerarywatch-lookup`, `-setup`, `-dns` or `-workers` and the domain, on the
   same Account API tokens page, when the teardown refused for want of a recorded account; and an
   expired one of those tokens that Cloudflare would not delete, which the teardown names in a line
   with Cloudflare's answer (D205).
3. **The zone and the domain, if you want them gone**: the zone's Overview, then Advanced Actions,
   then Remove from Cloudflare; the domain's auto-renew turned off; and Email Routing's rules, if
   section 4.6 set it up.
4. **Delete the fork**: its Settings, then General, then Danger Zone, Delete this repository. Its
   secrets, variable and logs go with it. **Expect** its page to answer 404.
5. **Close the member account**: in the management account's AWS Organizations console, AWS
   accounts, then the account, then Close. **Expect** it to read Suspended or Closed. Addresses
   verified by hand for more users (section 4.5) go with it; in an account kept open, delete each
   with `aws sesv2 delete-email-identity`. **API Gateway's service-linked role,
   `AWSServiceRoleForAPIGateway`, stays after the teardown, and the teardown's `policies` step
   says so** (D160): it is free, another API in the account MAY use it, and closing the account
   ends it. **Nothing is for you to do** about it.
6. **Google's OAuth client**, if section 4.6 made one.
7. **On your computer**: the values file, the AWS CLI's profile for the closed account, and the
   clone; and the saved file, as section 5.4 says.
8. **What a run with a mistyped domain left behind** (D229): **if `check` refused a domain you had
   mistyped, you MUST delete by hand what that run left**, since the right domain's teardown looks
   for neither:
   - **The saved file of the mistyped name**, `~/.itinerarywatch/<mistyped domain>.json`. **The
     right domain's own file, beside it, MUST NOT be deleted here**: section 5.4 says what it is for.
   - **The token named `itinerarywatch-lookup <mistyped domain>`**, if it is listed on the Account
     API tokens page (section 1.7). **It expires after 15 minutes but stays listed.**

   **If a run with that domain got past `check`, its saved file MUST NOT be deleted first**: run
   `uv run itinerarywatch teardown --domain <mistyped domain>`, which needs it.

### 5.4 Setting the domain up again

**A complete teardown keeps the saved file's AWS account id** (D190), so that a teardown run again
is a guarded no-op. **Setting the same domain up again works only in that account**; to set it up
in another, move `~/.itinerarywatch/example.com.json` aside first, as the teardown's last line says.
