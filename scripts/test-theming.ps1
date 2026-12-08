param([string]$Executable = 'target/release/examples/theming.exe')
# Opens the theming example, switches themes through UI Automation, edits the
# stylesheet on disk to exercise hot reload and saves screenshots under target/.
# It fails when a theme button does not change the theme named in the window,
# or when the stylesheet edit does not change what the window shows.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type -AssemblyName System.Drawing
. (Join-Path $(if ($PSScriptRoot) { $PSScriptRoot } else { 'scripts' }) 'uia.ps1')
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class ThemingNative {
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr window, IntPtr dc, uint flags);
}
'@

function Wait-Window([string]$Prefix) {
    for ($attempt = 0; $attempt -lt 100; $attempt++) {
        $windows = [System.Windows.Automation.AutomationElement]::RootElement.FindAll(
            [System.Windows.Automation.TreeScope]::Children, [System.Windows.Automation.Condition]::TrueCondition)
        foreach ($window in $windows) {
            if ($window.Current.Name.StartsWith($Prefix)) { return $window }
        }
        Start-Sleep -Milliseconds 100
    }
    throw "Window not found: $Prefix"
}
function Save-Window($Window, [string]$Name) {
    $rectangle = $Window.Current.BoundingRectangle
    $bitmap = New-Object System.Drawing.Bitmap -ArgumentList @([int]$rectangle.Width, [int]$rectangle.Height)
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $dc = $graphics.GetHdc()
    try {
        if (-not [ThemingNative]::PrintWindow([IntPtr]$Window.Current.NativeWindowHandle, $dc, 2)) { throw 'Window capture failed' }
    } finally { $graphics.ReleaseHdc($dc); $graphics.Dispose() }
    try {
        $imagePath = Join-Path (Get-Location) "target/$Name.png"
        $bitmap.Save($imagePath, [System.Drawing.Imaging.ImageFormat]::Png)
        Write-Output "Screenshot: $imagePath"
    } finally { $bitmap.Dispose() }
}

$stylesheet = Join-Path (Get-Location) 'examples/theming.style'
$original = [System.IO.File]::ReadAllText($stylesheet)
$info = New-Object System.Diagnostics.ProcessStartInfo
$info.FileName = (Resolve-Path -LiteralPath $Executable).Path
$info.UseShellExecute = $false
$process = [System.Diagnostics.Process]::Start($info)
try {
    $window = Wait-Window 'Glassmere / Theming'
    Start-Sleep -Seconds 2
    Save-Window $window 'theming-initial'
    Invoke-Element (Wait-Element $window 'Light theme')
    # The heading names the theme in use; the dot between the words is U+00B7.
    $null = Wait-Element $window "Theming $([char]0x00B7) light theme"
    Start-Sleep -Seconds 1
    Save-Window $window 'theming-light'
    # Hot reload: retint the primary class and the accent token, then restore.
    $edited = $original.Replace('#f59e0b', '#2563eb').Replace('#fbbf24', '#3b82f6').Replace('#d97706', '#1d4ed8')
    [System.IO.File]::WriteAllText($stylesheet, $edited)
    Start-Sleep -Seconds 2
    Save-Window $window 'theming-reloaded'
    if ((Get-FileHash -LiteralPath 'target/theming-light.png').Hash -eq (Get-FileHash -LiteralPath 'target/theming-reloaded.png').Hash) {
        throw 'The stylesheet edit did not change the window: hot reload failed'
    }
    Invoke-Element (Wait-Element $window 'Dark theme')
    $null = Wait-Element $window "Theming $([char]0x00B7) dark theme"
    Start-Sleep -Seconds 1
    Save-Window $window 'theming-dark-reloaded'
    Write-Output 'THEMING_OK'
} finally {
    [System.IO.File]::WriteAllText($stylesheet, $original)
    if (-not $process.HasExited) { $process.Kill(); $process.WaitForExit() }
}
