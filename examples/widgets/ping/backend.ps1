# Backend for the Ping widget: pings the configured hosts every few seconds and sends
# the results to Vijver as JSON lines (docs/widget-api.md, "Backends").
#   in:  {"type":"settings","data":{...}}  {"type":"request","id":n,"method":"pingNow"}
#   out: {"type":"state","data":{...}}     {"type":"reply","id":n,"result":...}
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$out = [Console]::Out
# A real async reader over stdin (Console.In reads synchronously).
$reader = New-Object System.IO.StreamReader([Console]::OpenStandardInput(), [System.Text.Encoding]::UTF8)

$hosts = @('1.1.1.1', 'github.com')
$interval = 5
$history = @{}
$next = [DateTime]::MinValue

function Send($message) {
    $out.WriteLine(($message | ConvertTo-Json -Compress -Depth 6))
    $out.Flush()
}

function Measure-Hosts {
    $ping = New-Object System.Net.NetworkInformation.Ping
    $results = @()
    foreach ($h in $hosts) {
        $ms = $null
        try {
            $reply = $ping.Send($h, 1500)
            if ($reply.Status -eq 'Success') { $ms = [int]$reply.RoundtripTime }
        } catch { }
        if (-not $history.ContainsKey($h)) { $history[$h] = New-Object System.Collections.ArrayList }
        [void]$history[$h].Add($(if ($null -eq $ms) { -1 } else { $ms }))
        while ($history[$h].Count -gt 20) { $history[$h].RemoveAt(0) }
        $results += , @{ host = $h; ms = $ms; history = @($history[$h]) }
    }
    Send @{ type = 'state'; data = @{ hosts = @($results); at = [DateTimeOffset]::Now.ToUnixTimeMilliseconds() } }
}

$read = $reader.ReadLineAsync()
while ($true) {
    if ($read.IsCompleted) {
        $line = $read.Result
        if ($null -eq $line) { break }  # Vijver closed stdin: stop
        try {
            $m = $line | ConvertFrom-Json
            if ($m.type -eq 'settings') {
                $list = "$($m.data.hosts)".Split(',') | ForEach-Object { $_.Trim() } | Where-Object { $_ } | Select-Object -First 5
                if ($list) { $hosts = @($list) }
                if ($m.data.interval -ge 1) { $interval = [int]$m.data.interval }
                $next = [DateTime]::MinValue
            } elseif ($m.type -eq 'request') {
                if ($m.method -eq 'pingNow') {
                    $next = [DateTime]::MinValue
                    Send @{ type = 'reply'; id = $m.id; result = $true }
                } else {
                    Send @{ type = 'reply'; id = $m.id; error = "no method $($m.method)" }
                }
            }
        } catch {
            [Console]::Error.WriteLine("bad message: $_")
        }
        $read = $reader.ReadLineAsync()
    }
    if ((Get-Date) -ge $next) {
        Measure-Hosts
        $next = (Get-Date).AddSeconds($interval)
    }
    Start-Sleep -Milliseconds 100
}
