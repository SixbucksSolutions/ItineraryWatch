#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Reports ItineraryWatch's milestones to Terry's swimcoach, following
# C:\Projects\swimcoach\docs\agents\swimcoach-reporting.md, which MUST be followed as written. Each
# milestone in milestones.json is a set of story cards on the ItineraryWatch localswim board, and
# its lanes are counted from that board. Adapted from agentspace's scripts\report-milestones.ps1.
#
# It runs on the laptop, in the keeper's session (D8): it needs the swimcoach CLI and the Bot
# credential, which are there only.
#
#   pwsh -NoProfile -File scripts\report-milestones.ps1          # report once, then exit
#   pwsh -NoProfile -File scripts\report-milestones.ps1 -Watch   # keep reporting
#   pwsh -NoProfile -File scripts\report-milestones.ps1 -DryRun  # print what would be sent
#
# With -Watch it polls the board every minute and reports a milestone when its lanes changed and 5
# minutes have passed since its last report, or when 10 minutes have passed regardless. It exits on
# a swimcoach authentication or config failure (exit 5 or 6), which is Terry's to fix.
#
# Each pass it also keeps a verbatim copy of milestones.json at
# %USERPROFILE%\.agentspace\milestones\itinerarywatch.json, from which agentspace's keeper reads
# each running turn's cap_hours to hold its idle backstop off (D93). -DryRun leaves it untouched.
#
# milestones.json:
# - A milestone's `tickets` are its story cards, never the epic card.
# - `cap_hours` is its wall-clock budget: the sum of its turns' budget_minutes for a release, the
#   turn's for a turn.
# - `seed_active_hours`, optional, is the active time it had before this reporter first ran for it;
#   without it, the first run starts from the wall-clock time since `start`.
# - The file MUST be edited as text, never rewritten from ConvertFrom-Json, which would turn each
#   `start` into a DateTime and lose its ISO 8601 form.
# - When Terry says a milestone is complete, it MUST be removed from the file before
#   `swimcoach stop` is sent: the running reporter re-reads the file each pass.
param([switch]$Watch, [switch]$DryRun)

$ErrorActionPreference = 'Stop'
$Project = 'ItineraryWatch'
$Board = '0f5ee483-43ae-4600-ab80-bc54f28f87ed'
$Localswim = 'C:\Projects\localswim\localswim.exe'
$Swimcoach = 'C:\Projects\swimcoach\bin\swimcoach.cmd'
$Config = Join-Path $PSScriptRoot 'milestones.json'
# agentspace's keeper reads each running turn's cap_hours from this copy, to hold its idle backstop
# off while a turn runs (D93). It MUST be a verbatim copy of $Config, so it is rewritten whenever its
# bytes differ, whoever changed either file.
$AgentspaceCopy = Join-Path $env:USERPROFILE '.agentspace\milestones\itinerarywatch.json'

function Sync-AgentspaceCopy {
  $fresh = (Test-Path $AgentspaceCopy) -and
    ((Get-FileHash $AgentspaceCopy -Algorithm SHA256).Hash -eq (Get-FileHash $Config -Algorithm SHA256).Hash)
  if ($fresh) { return }
  New-Item -ItemType Directory -Force (Split-Path $AgentspaceCopy) | Out-Null
  Copy-Item -LiteralPath $Config -Destination $AgentspaceCopy -Force
  Write-Output "$(Get-ClockStamp) Copied milestones.json to agentspace's copy."
}

function Get-Cards {
  . C:\Projects\claude-localswim-watcher\lib\env.ps1
  Set-LocalswimEnv
  try { $b = & $Localswim board get --view lanes $Board 2>$null | ConvertFrom-Json -Depth 20 }
  catch { $b = $null }
  finally { Clear-LocalswimEnv }
  # The board can be unreachable for a moment. A pass with no board MUST NOT end a watching
  # reporter: it reports nothing and tries again at the next poll.
  if (-not $b -or -not $b.lanes) { throw [System.IO.IOException]::new('the board could not be read') }
  $keys = @{}
  foreach ($l in $b.lanes) { $keys[$l.id] = $l.key }
  foreach ($c in $b.cards) { [pscustomobject]@{ Ticket = [int]$c.ticket; Lane = $keys[$c.lane_id]; Title = $c.title } }
}

function New-Report($m, $cards, [double]$active) {
  $mine = @($cards | Where-Object { $m.tickets -contains $_.Ticket })
  $count = { param($k) @($mine | Where-Object Lane -eq $k).Count }
  $report = [ordered]@{
    agent        = 'claude'
    project      = $Project
    milestone    = $m.name
    active_hours = [Math]::Min([Math]::Max([Math]::Round($active, 2), 0), 168)
    cap_hours    = $m.cap_hours
    lanes        = [ordered]@{
      ready_for_work   = & $count 'ready_for_work'
      in_progress      = & $count 'in_progress'
      needs_terry      = & $count 'needs_terry_action'
      ready_for_review = & $count 'ready_for_review'
      completed        = & $count 'completed'
    }
  }
  $waiting = @($mine | Where-Object Lane -eq 'needs_terry_action' | Sort-Object Ticket)
  if ($waiting) {
    $label = ($waiting[0].Title -split ' ')[0]
    $more = if ($waiting.Count -gt 1) { " and $($waiting.Count - 1) more" } else { '' }
    $report.needs_me = "$label$more on the ItineraryWatch board waits on you; see its card."
  }
  $report
}

function Send-Report($report) {
  $json = $report | ConvertTo-Json -Depth 5 -Compress
  $out = if ($DryRun) { $json | & $Swimcoach report --dry-run --file - 2>&1 | Out-String }
         else { $json | & $Swimcoach report --file - 2>&1 | Out-String }
  [pscustomobject]@{ Code = $LASTEXITCODE; Out = $out.Trim() }
}

# Per milestone, kept across runs under the profile:
# - when it was last reported, and its lanes then, so a restart never reports again inside
#   swimcoach's 5-minute limit;
# - its active hours, and when they were last counted. The clock runs only while at least one of
#   the milestone's cards is In Progress; a card waiting on Terry sits in Needs Terry, which pauses
#   it. Each poll adds at most 2 minutes, so time this script was not running is never counted.
$StateFile = Join-Path $env:USERPROFILE '.itinerarywatch\swimcoach-last.json'
$state = @{}
if (Test-Path $StateFile) { $state = Get-Content $StateFile -Raw | ConvertFrom-Json -AsHashtable }
function Save-State {
  New-Item -ItemType Directory -Force (Split-Path $StateFile) | Out-Null
  $state | ConvertTo-Json -Compress | Set-Content -NoNewline $StateFile
}
# The laptop's clock time, h:mmam, in the zone the system has now. .NET caches the local zone for
# the life of a process, so the cache MUST be cleared each time, or a reporter started before the
# laptop changed zone would print the old zone's times.
function Get-ClockStamp {
  [TimeZoneInfo]::ClearCachedData()
  (Get-Date).ToString('h:mmtt', [Globalization.CultureInfo]::InvariantCulture).ToLowerInvariant()
}
function Get-Time($v) { if ($v -is [DateTime]) { $v.ToUniversalTime() } else { ([DateTimeOffset]::Parse("$v")).UtcDateTime } }
while ($true) {
  $milestones = (Get-Content $Config -Raw | ConvertFrom-Json -DateKind String).milestones
  # Copied each pass the file is read, before the board, so that a pass with no board still keeps
  # agentspace's copy current. A failed copy MUST NOT stop the reporting.
  if (-not $DryRun) {
    try { Sync-AgentspaceCopy }
    catch { Write-Output "$(Get-ClockStamp) Could not copy milestones.json to agentspace's copy: $($_.Exception.Message)" }
  }
  try { $cards = @(Get-Cards) }
  catch [System.IO.IOException] {
    $stamp = Get-ClockStamp
    Write-Output "$stamp The board could not be read; no report this pass."
    if (-not $Watch) { exit 1 }
    Start-Sleep -Seconds 60
    continue
  }
  $now = [DateTime]::UtcNow
  foreach ($m in $milestones) {
    $st = $state[$m.name]
    if (-not $st) { $st = @{}; $state[$m.name] = $st }
    if ($null -eq $st.active) {
      $st.active = if ($null -ne $m.seed_active_hours) { [double]$m.seed_active_hours }
                   else { [Math]::Max(([DateTime]::UtcNow - (Get-Time $m.start)).TotalHours, 0) }
    }
    $inProgress = @($cards | Where-Object { $m.tickets -contains $_.Ticket -and $_.Lane -eq 'in_progress' }).Count
    if ($st.polled -and $inProgress -gt 0) {
      $dt = [Math]::Min(($now - (Get-Time $st.polled)).TotalMinutes, 2)
      if ($dt -gt 0) { $st.active = [double]$st.active + $dt / 60 }
    }
    if (-not $DryRun) { $st.polled = $now.ToString('o'); Save-State }

    $report = New-Report $m $cards ([double]$st.active)
    $lanes = $report.lanes | ConvertTo-Json -Compress
    $age = if ($st.at) { ($now - (Get-Time $st.at)).TotalMinutes } else { [double]::MaxValue }
    $changed = $st.lanes -ne $lanes
    if (-not ($DryRun -or $age -ge 10 -or ($changed -and $age -ge 5))) { continue }
    $r = Send-Report $report
    $stamp = Get-ClockStamp
    switch ($r.Code) {
      0 {
        if (-not $DryRun) { $st.at = $now.ToString('o'); $st.lanes = $lanes; Save-State }
        Write-Host "$stamp $($m.name): $($r.Out)"
      }
      { $_ -in 5, 6 } { Write-Output "$stamp $($m.name): swimcoach exit $($r.Code), Terry's to fix: $($r.Out)"; exit $r.Code }
      default { if (-not $DryRun) { $st.at = $now.ToString('o'); Save-State }; Write-Output "$stamp $($m.name): swimcoach exit $($r.Code): $($r.Out)" }
    }
  }
  if (-not $Watch) { break }
  Start-Sleep -Seconds 60
}
