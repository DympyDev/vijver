# Windows desktop test. Only send keys to our own test process's exact HWND.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
Add-Type -Namespace KeyboardTest -Name Native -MemberDefinition '
    [System.Runtime.InteropServices.DllImport("user32.dll")]
    public static extern uint GetWindowThreadProcessId(IntPtr window,out uint process);
    [System.Runtime.InteropServices.DllImport("user32.dll", CharSet=System.Runtime.InteropServices.CharSet.Unicode)]
    public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr prev, IntPtr cls, string name);
    [System.Runtime.InteropServices.DllImport("user32.dll")]
    public static extern bool PostMessage(IntPtr window,uint msg,IntPtr key,IntPtr data);
    [System.Runtime.InteropServices.DllImport("user32.dll")]
    public static extern uint MapVirtualKey(uint key,uint type);'

$build = cargo test --manifest-path "$PSScriptRoot\..\Cargo.toml" --locked --bin vijver --no-run --message-format=json
if ($LASTEXITCODE) {throw 'Failed to build the Settings test host'}
$hostExe = $build | ForEach-Object { $_ | ConvertFrom-Json } |
    Where-Object { $_.executable -and $_.target.name -eq 'vijver' -and $_.profile.test } |
    Select-Object -ExpandProperty executable -Last 1
if (!$hostExe) { throw 'Could not locate the Settings test host' }

function Send-FixtureKey([uint32]$Code) {
    $pidCheck = [uint32]0
    $null = [KeyboardTest.Native]::GetWindowThreadProcessId($hwnd,[ref]$pidCheck)
    if ($p.HasExited -or $pidCheck -ne $p.Id) {throw 'Test window closed unexpectedly'}
    $data = 1 -bor ([KeyboardTest.Native]::MapVirtualKey($Code,0) -shl 16)
    if (![KeyboardTest.Native]::PostMessage($hwnd,0x100,$Code,$data) -or
        ![KeyboardTest.Native]::PostMessage($hwnd,0x101,$Code,([int64]$data -bor 0xc0000000L))) {
        throw 'Failed to deliver a key to the test window'
    }
    Start-Sleep -Milliseconds 100
}

function Get-FixtureControls {
    $window.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
}
function Assert-FixtureState([string]$Expected) {
    for ($i=0; $i -lt 25; $i++) {
        $names = @(Get-FixtureControls | ForEach-Object { $_.Current.Name })
        if ($names -like "*$Expected*") { return }
        Start-Sleep -Milliseconds 80
    }
    throw "Expected $Expected. Found $names"
}

$p = Start-Process -FilePath $hostExe -ArgumentList '--ignored','--exact','settings::keyboard_test::settings_controls_fixture','--nocapture' -WindowStyle Hidden -PassThru
try {
    $owner = [uint32]0
    for ($i=0; $i -lt 60; $i++) {
        if ($p.HasExited) {throw "Test host exited early ($($p.ExitCode))"}
        $hwnd = [IntPtr]::Zero
        while (($hwnd = [KeyboardTest.Native]::FindWindowEx(0,$hwnd,0,'Vijver keyboard test')) -ne 0) {
            $null = [KeyboardTest.Native]::GetWindowThreadProcessId($hwnd,[ref]$owner)
            if ($owner -eq $p.Id) {break}
        }
        if ($owner -eq $p.Id) {break}
        Start-Sleep -Milliseconds 150
    }
    if ($owner -ne $p.Id) {throw 'Missing keyboard test window'}
    Start-Sleep -Milliseconds 700
    $window = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
    Assert-FixtureState 'pages=0 switch=false number=0'
    $controls = @(Get-FixtureControls)
    $names = @($controls | ForEach-Object { $_.Current.Name })
    foreach ($name in @('Open System','Unavailable','Example switch','Decrease','Increase','English','Nederlands','Example field','Finish')) {
        if ($names -notcontains $name) {throw "Missing accessible name $name. Found $names"}
    }
    foreach ($control in $controls) {
        if ($control.Current.Name -in @('Unavailable','Decrease') -and $control.Current.IsEnabled) {
            throw "Disabled control announced as enabled ($($control.Current.Name))"
        }
    }
    $switch = $controls | Where-Object { $_.Current.Name -eq 'Example switch' } | Select-Object -First 1
    $state = $switch.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern)
    if ($state.Current.ToggleState -ne [System.Windows.Automation.ToggleState]::Off) {throw 'Expected an unchecked switch'}
    Send-FixtureKey 9     # Tab
    Send-FixtureKey 13    # Enter opens the page
    Assert-FixtureState 'pages=1'
    Send-FixtureKey 27    # Esc goes back
    Assert-FixtureState 'pages=0'
    Send-FixtureKey 9     # disabled switch is skipped
    Send-FixtureKey 32    # Space
    Assert-FixtureState 'switch=true'
    if ($state.Current.ToggleState -ne [System.Windows.Automation.ToggleState]::On) {throw 'Screen reader did not receive the new switch state'}
    Send-FixtureKey 9     # disabled decrement is skipped
    Send-FixtureKey 13
    Assert-FixtureState 'number=1'
    Send-FixtureKey 9
    Send-FixtureKey 39    # right arrow in the choice group
    Send-FixtureKey 32
    Assert-FixtureState 'choice=nl'
    Send-FixtureKey 9
    Send-FixtureKey 32
    Assert-FixtureState 'done=true'
    Send-FixtureKey 9
    Send-FixtureKey 13
    Assert-FixtureState 'field=fixture'
    $null = [KeyboardTest.Native]::PostMessage($hwnd,16,0,0)
    if (!$p.WaitForExit(6000) -or $p.ExitCode) {throw 'Keyboard test did not close normally'}
    'Keyboard traversal, disabled controls, navigation, toggles, stepper, choices and field submission passed'
} finally {
    if (!$p.HasExited) { $p.Kill(); $p.WaitForExit() }
}
