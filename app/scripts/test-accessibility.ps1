# Run in pwsh on Windows with a built executable. The hidden, separate
# recovery root never starts the shell or competes for global shortcuts.
param([Parameter(Mandatory)][string]$Exe, [switch]$Dutch)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$exePath = (Resolve-Path -LiteralPath $Exe).Path
$saved = @($env:APPDATA, $env:LOCALAPPDATA, $env:USERPROFILE)
$root = Join-Path ([System.IO.Path]::GetTempPath()) ('vijver-smoke-' + [guid]::NewGuid().ToString('N'))
$folder = Join-Path $root 'vijver'
$null = New-Item -ItemType Directory -Path $folder
$file = Join-Path $folder 'config.toml'
$initial = if ($Dutch) { "language = 'nl'" } else { 'theme = 123' }
$dialog = if ($Dutch) { 'Vijver veilige modus' } else { 'Vijver safe mode' }
$labels = if ($Dutch) {
  @('Opnieuw controleren','Open config.toml','Instellingenmap','Logboek openen','Sluiten','Diagnoserapport exporteren','Lijst vernieuwen','Herstellen','Herstel bevestigen','Annuleren')
} else {
  @('Check again','Open config.toml','Settings folder','Open log','Close','Export diagnostic report','Refresh list','Restore','Confirm restore','Cancel')
}
[System.IO.File]::WriteAllText($file,$initial)
$p = $null
try {
  $env:APPDATA = $root
  $env:LOCALAPPDATA = $root
  $env:USERPROFILE = $root
  $p = Start-Process -FilePath $exePath -ArgumentList '--safe-mode' -WindowStyle Hidden -PassThru
  Add-Type -Namespace Smoke -Name Recovery -MemberDefinition '
    [System.Runtime.InteropServices.DllImport("user32.dll", CharSet=System.Runtime.InteropServices.CharSet.Unicode)]
    public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr prev, IntPtr cls, IntPtr name);
    [System.Runtime.InteropServices.DllImport("user32.dll",CharSet=System.Runtime.InteropServices.CharSet.Unicode)]
    public static extern int GetWindowText(IntPtr hwnd,System.Text.StringBuilder sb,int size);
    [System.Runtime.InteropServices.DllImport("user32.dll")]
    public static extern uint GetWindowThreadProcessId(IntPtr window,out uint process);
    [System.Runtime.InteropServices.DllImport("user32.dll")]
    public static extern IntPtr SendMessageTimeout(IntPtr window,uint msg,IntPtr w,IntPtr l,uint flags,uint timeout,out IntPtr result);'
  $hwnd=[IntPtr]::Zero
  $owner=[uint32]0
  for ($i=0; $i -lt 25; $i++) {
    Start-Sleep -Milliseconds 250
    $p.Refresh()
    if ($p.HasExited) {throw "Recovery exited early with $($p.ExitCode)"}
    do {
      $hwnd=[Smoke.Recovery]::FindWindowEx(0,$hwnd,0,0)
      if ($hwnd -eq 0) {break}
      $null=[Smoke.Recovery]::GetWindowThreadProcessId($hwnd,[ref]$owner)
      if ($owner -eq $p.Id) {
         $title=[System.Text.StringBuilder]::new(200)
         $null=[Smoke.Recovery]::GetWindowText($hwnd,$title,200)
         if ($title.ToString() -ne $dialog) {$owner=[uint32]0}
      }
    } while ($owner -ne $p.Id)
    if ($owner -eq $p.Id) {break}
  }
  Start-Sleep -Milliseconds 800
  $p.Refresh()
  $r=[IntPtr]::Zero
  if ($owner -ne $p.Id -or $hwnd -eq 0 -or ![Smoke.Recovery]::SendMessageTimeout($hwnd,0,0,0,2,2000,[ref]$r)) {throw "No responsive recovery window (owner $owner, hwnd $hwnd, expected $($p.Id))"}
  if ([System.IO.File]::ReadAllText($file) -ne $initial -or (Get-ChildItem -LiteralPath $folder).Count -ne 1) {throw 'Recovery modified the configuration folder'}
  $window = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
  $buttons = $window.FindAll([System.Windows.Automation.TreeScope]::Descendants,
    [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ControlTypeProperty,
      [System.Windows.Automation.ControlType]::Button))
  $names = @($buttons | ForEach-Object { $_.Current.Name })
  foreach ($name in $labels[0..6]) {
    if ($names -notcontains $name) { throw "Missing accessible button $name. Found $names" }
  }
  $check = $buttons | Where-Object { $_.Current.Name -eq $labels[0] } | Select-Object -First 1
  $invoke = $check.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
  $invoke.Invoke()
  $export = $buttons | Where-Object { $_.Current.Name -eq $labels[5] } | Select-Object -First 1
  $export.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
  $exports = Join-Path $folder 'exports'
  for ($i=0; $i -lt 30; $i++) {
    Start-Sleep -Milliseconds 100
    $reports = @(Get-ChildItem -LiteralPath $exports -Filter 'vijver-diagnostics-*.txt' -File -ErrorAction SilentlyContinue)
    if ($reports.Count) { break }
  }
  if ($reports.Count -ne 1) {throw 'Expected one safe-mode report'}
  $report = [System.IO.File]::ReadAllText($reports[0].FullName)
  $expected = if ($Dutch) { 'valid · true' } else { 'valid · false' }
  if ($report -notmatch $expected -or $report -match 'theme = 123|Widget backends' -or $report.Contains($root)) {throw 'Unexpected safe-mode report contents'}
  if ([System.IO.File]::ReadAllText($file) -ne $initial) {throw 'Export changed the settings file'}
  [System.IO.File]::Delete($reports[0].FullName)
  [System.IO.Directory]::Delete($exports)
  $backups = Join-Path $folder 'backups'
  $null = New-Item -ItemType Directory -Path $backups
  $valid = "theme = 'dark'"
  [System.IO.File]::WriteAllText((Join-Path $backups 'saved-1-Smoke.toml'), $valid)
  function Invoke-RecoveryButton([string]$Label) {
    $match = [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::NameProperty, $Label)
    for ($i=0; $i -lt 30; $i++) {
      $button = $window.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $match)
      if ($button) {
        $button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
        return
      }
      Start-Sleep -Milliseconds 100
    }
    throw "Missing $Label"
  }
  Invoke-RecoveryButton $labels[6]
  Invoke-RecoveryButton $labels[7]
  Invoke-RecoveryButton $labels[7]
  Invoke-RecoveryButton $labels[9] # Cancel must leave the settings untouched
  Invoke-RecoveryButton $labels[7]
  Start-Sleep -Milliseconds 250
  if ([System.IO.File]::ReadAllText($file) -ne $initial) {throw 'Restore ran before confirmation'}
  Invoke-RecoveryButton $labels[8]
  for ($i=0; $i -lt 30; $i++) {
    Start-Sleep -Milliseconds 100
    if ([System.IO.File]::ReadAllText($file) -eq $valid) { break }
  }
  $pattern = if ($Dutch) { 'auto-*.toml' } else { 'unreadable-*.bak' }
  $old = @(Get-ChildItem -LiteralPath $backups -File -Filter $pattern | Where-Object { [IO.File]::ReadAllText($_.FullName) -eq $initial })
  if ([System.IO.File]::ReadAllText($file) -ne $valid -or $old.Count -ne 1 -or [System.IO.File]::ReadAllText($old[0].FullName) -ne $initial) {
    throw 'Restore failed to keep the original file'
  }
  Write-Output 'Recovery controls are accessible. Report export preserved the file and confirmed restore backed it up.'
  if (![Smoke.Recovery]::SendMessageTimeout($hwnd,16,0,0,2,2000,[ref]$r) -or !$p.WaitForExit(6000)) {throw 'Did not close normally'}
  if ($p.ExitCode) { throw "Recovery exited with $($p.ExitCode)" }
} finally {
  $env:APPDATA, $env:LOCALAPPDATA, $env:USERPROFILE = $saved
  if ($p -and !$p.HasExited) {$p.Kill(); $p.WaitForExit()}
  if ([System.IO.File]::ReadAllText($file) -in @($initial,"theme = 'dark'")) {[System.IO.File]::Delete($file)}
  $backupDir = Join-Path $folder 'backups'
  if (Test-Path -LiteralPath $backupDir) {
    foreach ($entry in Get-ChildItem -LiteralPath $backupDir -File) {
      if ($entry.Name -match '^(saved-1-Smoke\.toml|unreadable-\d+\.bak|auto-\d+\.toml)$') {[System.IO.File]::Delete($entry.FullName)}
    }
    if (!(Get-ChildItem -LiteralPath $backupDir -Force)) {[System.IO.Directory]::Delete($backupDir)}
  }
  foreach ($d in @($folder,$root)) { if (!(Get-ChildItem -LiteralPath $d -Force)) {[System.IO.Directory]::Delete($d)} }
}
