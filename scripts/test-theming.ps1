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

# How many pixels of a saved screenshot, sampled every fourth in each direction,
# are exactly this colour.
function Get-PixelCount([string]$Path, [int]$Red, [int]$Green, [int]$Blue) {
    # .NET resolves a relative path against the process directory, not Set-Location.
    $bitmap = New-Object System.Drawing.Bitmap -ArgumentList @((Join-Path (Get-Location) $Path))
    try {
        $count = 0
        for ($y = 0; $y -lt $bitmap.Height; $y += 4) {
            for ($x = 0; $x -lt $bitmap.Width; $x += 4) {
                $pixel = $bitmap.GetPixel($x, $y)
                if ($pixel.R -eq $Red -and $pixel.G -eq $Green -and $pixel.B -eq $Blue) { $count++ }
            }
        }
        $count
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
    # The window starts with the OS theme, so go to the other one first: on a
    # light OS the light heading would be there before the click.
    Invoke-Element (Wait-Element $window 'Dark theme')
    $null = Wait-Element $window "Theming $([char]0x00B7) dark theme"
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
    # The primary buttons are #f59e0b (245,158,11) and the edit makes them
    # #2563eb (37,99,235): any other pixel that changed (a caret, a hover)
    # does not count.
    $amberBefore = Get-PixelCount 'target/theming-light.png' 245 158 11
    $amberAfter = Get-PixelCount 'target/theming-reloaded.png' 245 158 11
    $blueAfter = Get-PixelCount 'target/theming-reloaded.png' 37 99 235
    Write-Output "PRIMARY amber $amberBefore -> $amberAfter, blue after $blueAfter"
    if ($amberBefore -eq 0) { throw 'No primary button was painted amber before the edit' }
    if ($amberAfter -ge $amberBefore -or $blueAfter -eq 0) {
        throw 'The stylesheet edit did not retint the primary buttons: hot reload failed'
    }
    Invoke-Element (Wait-Element $window 'Dark theme')
    $null = Wait-Element $window "Theming $([char]0x00B7) dark theme"
    Start-Sleep -Seconds 1
    Save-Window $window 'theming-dark-reloaded'
    if ($process.HasExited -and $process.ExitCode -ne 0) { throw "The app exited with code $($process.ExitCode)" }
    Write-Output 'THEMING_OK'
} finally {
    [System.IO.File]::WriteAllText($stylesheet, $original)
    if (-not $process.HasExited) { $process.Kill(); $process.WaitForExit() }
}
