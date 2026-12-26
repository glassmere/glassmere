param([string]$Executable = 'target/release/examples/platform.exe')
# Opens the save dialog of the platform example through UI Automation and has
# the window under it repaint once, as an animation would. It fails when that
# keeps a core busy, as then the dialog's timers starve and its list stays
# empty, when the window takes input while the dialog is open, or
# when the answer of the dialog does not arrive in the window. Nothing is
# written, but the folder the dialog opens in must not have a notes.txt yet.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
. (Join-Path $(if ($PSScriptRoot) { $PSScriptRoot } else { 'scripts' }) 'uia.ps1')
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class DialogNative {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string type, string title);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr window, uint message, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr window);
    [DllImport("user32.dll")] public static extern bool InvalidateRect(IntPtr window, IntPtr area, bool erase);
}
'@
$title = 'Save the notes'

function Wait-Dialog {
    for ($attempt = 0; $attempt -lt 100; $attempt++) {
        $dialog = [DialogNative]::FindWindow('#32770', $title)
        if ($dialog -ne [IntPtr]::Zero) { return $dialog }
        Start-Sleep -Milliseconds 100
    }
    throw 'The dialog did not open'
}
function Close-Dialog([IntPtr]$Dialog, [int]$Button) {
    # WM_COMMAND with IDOK or IDCANCEL: the names of the buttons are translated.
    # A dialog that is still loading drops it, so it is sent until one arrives.
    for ($attempt = 0; $attempt -lt 20; $attempt++) {
        $null = [DialogNative]::PostMessage($Dialog, 0x0111, [IntPtr]$Button, [IntPtr]::Zero)
        Start-Sleep -Milliseconds 500
        if ([DialogNative]::FindWindow('#32770', $title) -eq [IntPtr]::Zero) { return }
    }
    throw 'The dialog did not close'
}

$process = Start-Process -FilePath (Resolve-Path -LiteralPath $Executable).Path -PassThru
try {
    $window = Wait-Window 'Glassmere'
    $handle = [IntPtr]$window.Current.NativeWindowHandle
    Invoke-Element (Wait-Element $window 'Save as...')
    $dialog = Wait-Dialog
    if ([DialogNative]::IsWindowEnabled($handle)) { throw 'The window takes input while its dialog is open' }
    if (-not [DialogNative]::InvalidateRect($handle, [IntPtr]::Zero, $false)) { throw 'The window was not told to repaint' }
    # What the dialog needs to load is over by then.
    Start-Sleep -Seconds 3
    $process.Refresh()
    $before = $process.TotalProcessorTime.TotalSeconds
    Start-Sleep -Seconds 3
    $process.Refresh()
    $busy = ($process.TotalProcessorTime.TotalSeconds - $before) / 3
    Write-Output ('BUSY {0:p0} of a core with the dialog open' -f $busy)
    if ($busy -gt 0.5) { throw 'The application keeps a core busy while the dialog is open' }
    Close-Dialog $dialog 2
    Start-Sleep -Milliseconds 500
    if (-not [DialogNative]::IsWindowEnabled($handle)) { throw 'The window takes no input after its dialog closed' }
    $null = Wait-Element $window 'Chosen in a dialog: nothing'

    Invoke-Element (Wait-Element $window 'Save as...')
    Close-Dialog (Wait-Dialog) 1
    $shown = ''
    for ($attempt = 0; $attempt -lt 50 -and -not $shown; $attempt++) {
        $shown = Find-Label $window 'Chosen in a dialog: *notes.txt'
        if (-not $shown) { Start-Sleep -Milliseconds 100 }
    }
    if (-not $shown) { throw 'The name accepted in the dialog did not arrive in the window' }
    if ($process.HasExited) { throw "The app exited with code $($process.ExitCode)" }
    Write-Output "ANSWERED $shown"
    Write-Output 'FILE_DIALOG_OK'
} finally {
    if (-not $process.HasExited) { $process.Kill(); $process.WaitForExit() }
}
