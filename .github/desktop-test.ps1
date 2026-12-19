$ErrorActionPreference = "Stop"
$env:NETDOCTOR_DATA_DIR = Join-Path $env:RUNNER_TEMP ("nd-" + [guid]::NewGuid())
$timer = [Diagnostics.Stopwatch]::StartNew()
$p = Start-Process -FilePath .\target\release\netdoctor-gui.exe -PassThru
try {
    do {
        Start-Sleep -Milliseconds 100
        $p.Refresh()
        if ($p.HasExited) { throw "NetDoctor s'est interrompu au démarrage" }
    } while ($p.MainWindowHandle -eq 0 -and $timer.Elapsed.TotalSeconds -lt 20)
    if ($p.MainWindowHandle -eq 0 -or $p.MainWindowTitle -ne "NetDoctor") { throw "Fenêtre introuvable" }
    Write-Output "Fenêtre détectée en $($timer.ElapsedMilliseconds) ms"
    if (!$p.CloseMainWindow() -or !$p.WaitForExit(10000) -or $p.ExitCode -ne 0) { throw "Erreur à la fermeture" }
} finally {
    if (!$p.HasExited) { $p.Kill() }
    $p.Dispose()
    Remove-Item Env:NETDOCTOR_DATA_DIR
}
