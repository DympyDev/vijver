# {{name}}'s backend: Vijver runs it in the widget's folder while the widget is in the
# sidebar, and talks to it in JSON lines over stdin and stdout:
# https://vijver-shell.app/build/widget-api/#programs-and-backends
#
# In:  {"type":"settings","data":{…}}, {"type":"request","id":1,"method":"…","params":…}
# Out: {"type":"state","data":…}, {"type":"reply","id":1,"result":…} (or "error"),
#      {"type":"log","message":"…"}
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

function Send($message) {
    [Console]::Out.WriteLine(($message | ConvertTo-Json -Compress -Depth 10))
    [Console]::Out.Flush()
}

# What the widget shows: host.on("backend", …) gets it.
function Send-State {
    Send @{ type = 'state'; data = @{ time = (Get-Date -Format 'HH:mm:ss') } }
}

$settings = @{}
# A reader over the raw stream: [Console]::In blocks in ReadLineAsync on Windows PowerShell.
$stdin = [IO.StreamReader]::new([Console]::OpenStandardInput(), [Text.UTF8Encoding]::new($false))
$line = $stdin.ReadLineAsync()
Send @{ type = 'log'; message = "started (PowerShell $($PSVersionTable.PSVersion))" }
Send-State
$next = (Get-Date).AddSeconds(5)
while ($true) {
    # A message, or every 5 seconds the state.
    $wait = [Math]::Max(0, [int]($next - (Get-Date)).TotalMilliseconds)
    if ($line.Wait($wait)) {
        if ($null -eq $line.Result) { break } # Vijver closed stdin: time to go.
        $message = $line.Result | ConvertFrom-Json
        $line = $stdin.ReadLineAsync()
        switch ($message.type) {
            'settings' { $settings = $message.data }
            'request' {
                if ($message.method -eq 'hello') {
                    Send @{ type = 'reply'; id = $message.id; result = "Hello!" }
                } else {
                    Send @{ type = 'reply'; id = $message.id; error = "no method $($message.method)" }
                }
            }
        }
    } else {
        Send-State
        $next = (Get-Date).AddSeconds(5)
    }
}
