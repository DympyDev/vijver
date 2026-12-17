# Run in pwsh on Windows with a built executable. The hidden, separate
# recovery root never starts the shell or competes for global shortcuts.
param([Parameter(Mandatory)][string]$Exe)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$exePath = (Resolve-Path -LiteralPath $Exe).Path
$saved = @($env:APPDATA, $env:LOCALAPPDATA, $env:USERPROFILE)
$root = Join-Path ([System.IO.Path]::GetTempPath()) ('vijver-smoke-' + [guid]::NewGuid().ToString('N'))
$folder = Join-Path $root 'vijver'
$null = New-Item -ItemType Directory -Path $folder
$file = Join-Path $folder 'config.toml'
[System.IO.File]::WriteAllText($file,'theme = 123')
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
         if ($title.ToString() -ne 'Vijver safe mode') {$owner=[uint32]0}
      }
    } while ($owner -ne $p.Id)
    if ($owner -eq $p.Id) {break}
  }
  Start-Sleep -Milliseconds 800
  $p.Refresh()
  $r=[IntPtr]::Zero
  if ($owner -ne $p.Id -or $hwnd -eq 0 -or ![Smoke.Recovery]::SendMessageTimeout($hwnd,0,0,0,2,2000,[ref]$r)) {throw "No responsive recovery window (owner $owner, hwnd $hwnd, expected $($p.Id))"}
  if ([System.IO.File]::ReadAllText($file) -ne 'theme = 123' -or (Get-ChildItem -LiteralPath $folder).Count -ne 1) {throw 'Recovery modified the configuration folder'}
  $window = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
  $buttons = $window.FindAll([System.Windows.Automation.TreeScope]::Descendants,
    [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ControlTypeProperty,
      [System.Windows.Automation.ControlType]::Button))
  $names = @($buttons | ForEach-Object { $_.Current.Name })
  foreach ($name in @('Check again','Open config.toml','Settings folder','Open log','Close')) {
    if ($names -notcontains $name) { throw "Missing accessible button $name. Found $names" }
  }
  $check = $buttons | Where-Object { $_.Current.Name -eq 'Check again' } | Select-Object -First 1
  $invoke = $check.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
  $invoke.Invoke()
  Write-Output 'Recovery buttons have names, and UI Automation can invoke Check again.'
  if (![Smoke.Recovery]::SendMessageTimeout($hwnd,16,0,0,2,2000,[ref]$r) -or !$p.WaitForExit(6000)) {throw 'Did not close normally'}
  if ($p.ExitCode) { throw "Recovery exited with $($p.ExitCode)" }
} finally {
  $env:APPDATA, $env:LOCALAPPDATA, $env:USERPROFILE = $saved
  if ($p -and !$p.HasExited) {$p.Kill(); $p.WaitForExit()}
  if ([System.IO.File]::ReadAllText($file) -eq 'theme = 123') {[System.IO.File]::Delete($file)}
  foreach ($d in @($folder,$root)) { if (!(Get-ChildItem -LiteralPath $d -Force)) {[System.IO.Directory]::Delete($d)} }
}
