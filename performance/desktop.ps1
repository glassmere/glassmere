<#
.SYNOPSIS
Desktop measurements on Windows: startup stages, idle memory, CPU and wakeups,
GPU memory, and the cost of more windows. Writes CSV files to -Out.

.DESCRIPTION
Every window is started with SW_SHOWNOACTIVATE, so it shows without taking the
keyboard focus, and the script stops if the foreground window ever becomes
one of its own. Nothing moves the pointer. See BENCHMARK_METHODOLOGY.md.

    performance\desktop.ps1 -Mode env     -Out performance\raw\<run>
    performance\desktop.ps1 -Mode startup -Out ... -Runs 30 -Renderer gpu
    performance\desktop.ps1 -Mode idle    -Out ... -Renderer cpu
    performance\desktop.ps1 -Mode windows -Out ... -Windows 1,2,5,10
#>
param(
    [ValidateSet('env', 'startup', 'idle', 'windows')] [string]$Mode = 'startup',
    [string]$Executable = 'target\release\glassmere-perf-minimal.exe',
    [Parameter(Mandatory = $true)] [string]$Out,
    # adaptive: what an app gets by default. gpu: a Direct3D 12 device from the start.
    [ValidateSet('adaptive', 'gpu', 'cpu')] [string]$Renderer = 'adaptive',
    [ValidateRange(1, 1000)] [int]$Runs = 30,
    [ValidateRange(0, 600)] [int]$SettleSeconds = 10,
    [ValidateRange(1, 3600)] [int]$IdleSeconds = 60,
    [int[]]$Windows = @(1, 2, 5, 10)
)
$ErrorActionPreference = 'Stop'
$null = New-Item -ItemType Directory -Force -Path $Out

Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using Microsoft.Win32.SafeHandles;

public sealed class Probe {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct StartupInfo {
        public int cb; public string reserved, desktop, title;
        public int x, y, width, height, columns, rows, fill, flags;
        public short show, reserved2; public IntPtr reserved3, input, output, error;
    }
    [StructLayout(LayoutKind.Sequential)]
    struct ProcessInformation { public IntPtr process, thread; public int processId, threadId; }
    [StructLayout(LayoutKind.Sequential)]
    struct SecurityAttributes { public int length; public IntPtr descriptor; public bool inherit; }
    [StructLayout(LayoutKind.Sequential)]
    public struct Memory {
        public uint cb, PageFaultCount;
        public UIntPtr PeakWorkingSetSize, WorkingSetSize;
        public UIntPtr QuotaPeakPagedPoolUsage, QuotaPagedPoolUsage;
        public UIntPtr QuotaPeakNonPagedPoolUsage, QuotaNonPagedPoolUsage;
        public UIntPtr PagefileUsage, PeakPagefileUsage, PrivateUsage;
        public UIntPtr PrivateWorkingSetSize;
        public ulong SharedCommitUsage;
    }
    delegate bool WindowVisitor(IntPtr window, IntPtr data);

    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern bool CreateProcessW(string application, StringBuilder command, IntPtr processAttributes,
        IntPtr threadAttributes, bool inherit, uint flags, IntPtr environment, string directory,
        ref StartupInfo startup, out ProcessInformation information);
    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool CreatePipe(out IntPtr read, out IntPtr write, ref SecurityAttributes attributes, int size);
    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool SetHandleInformation(IntPtr handle, uint mask, uint flags);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);
    [DllImport("kernel32.dll")] static extern bool QueryProcessCycleTime(IntPtr process, out ulong cycles);
    [DllImport("kernel32.dll")] static extern bool QueryThreadCycleTime(IntPtr thread, out ulong cycles);
    [DllImport("kernel32.dll")] static extern IntPtr GetCurrentThread();
    [DllImport("psapi.dll", SetLastError = true)]
    static extern bool GetProcessMemoryInfo(IntPtr process, ref Memory counters, uint size);
    [DllImport("ntdll.dll")] static extern int NtQuerySystemInformation(int type, IntPtr buffer, int size, out int needed);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out int processId);
    [DllImport("user32.dll")] static extern bool EnumWindows(WindowVisitor visitor, IntPtr data);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr window, uint message, IntPtr w, IntPtr l);

    public Process Process;
    public long Launched;
    StreamReader errors;

    // Starts `command` without activating its window, its standard error
    // read through a pipe, and the environment of this process.
    public static Probe Start(string executable, string arguments) {
        var attributes = new SecurityAttributes();
        attributes.length = Marshal.SizeOf(attributes);
        attributes.inherit = true;
        IntPtr read, write;
        if (!CreatePipe(out read, out write, ref attributes, 0)) throw new System.ComponentModel.Win32Exception();
        SetHandleInformation(read, 1, 0);
        var startup = new StartupInfo();
        startup.cb = Marshal.SizeOf(startup);
        startup.flags = 0x1 | 0x100; // STARTF_USESHOWWINDOW | STARTF_USESTDHANDLES
        startup.show = 4;            // SW_SHOWNOACTIVATE
        startup.output = write;
        startup.error = write;
        var command = new StringBuilder("\"" + executable + "\" " + arguments);
        ProcessInformation information;
        var probe = new Probe();
        probe.Launched = Stopwatch.GetTimestamp();
        if (!CreateProcessW(executable, command, IntPtr.Zero, IntPtr.Zero, true, 0, IntPtr.Zero, null,
                ref startup, out information))
            throw new System.ComponentModel.Win32Exception();
        CloseHandle(write);
        CloseHandle(information.thread);
        CloseHandle(information.process);
        probe.Process = Process.GetProcessById(information.processId);
        probe.errors = new StreamReader(new FileStream(new SafeFileHandle(read, true), FileAccess.Read));
        return probe;
    }

    // The next line of standard error, with when it arrived in milliseconds
    // since the launch; null at the end of the stream.
    public string ReadLine(out double atMs) {
        string line = errors.ReadLine();
        atMs = (Stopwatch.GetTimestamp() - Launched) * 1000.0 / Stopwatch.Frequency;
        return line;
    }

    public string ReadToEnd() { return errors.ReadToEnd(); }

    public Memory ReadMemory() {
        var counters = new Memory();
        counters.cb = (uint)Marshal.SizeOf(typeof(Memory));
        if (!GetProcessMemoryInfo(Process.Handle, ref counters, counters.cb))
            throw new System.ComponentModel.Win32Exception();
        return counters;
    }

    public ulong Cycles() {
        ulong cycles;
        QueryProcessCycleTime(Process.Handle, out cycles);
        return cycles;
    }

    // Cycles a second of the clock QueryProcessCycleTime counts in, from a
    // thread that spins for `milliseconds`.
    public static double CycleRate(int milliseconds) {
        ulong before, after;
        var watch = Stopwatch.StartNew();
        QueryThreadCycleTime(GetCurrentThread(), out before);
        while (watch.ElapsedMilliseconds < milliseconds) { }
        QueryThreadCycleTime(GetCurrentThread(), out after);
        return (after - before) / watch.Elapsed.TotalSeconds;
    }

    // The context switches into every thread of the process so far: each is
    // a time one of its threads woke up.
    public long ContextSwitches() {
        int size = 1 << 20;
        while (true) {
            IntPtr buffer = Marshal.AllocHGlobal(size);
            try {
                int needed;
                int status = NtQuerySystemInformation(5, buffer, size, out needed);
                if (status == unchecked((int)0xC0000004)) { size = Math.Max(size * 2, needed + 65536); continue; }
                if (status != 0) throw new InvalidOperationException("NtQuerySystemInformation " + status);
                long offset = 0;
                while (true) {
                    IntPtr entry = new IntPtr(buffer.ToInt64() + offset);
                    int threads = Marshal.ReadInt32(entry, 4);
                    long id = Marshal.ReadIntPtr(entry, 80).ToInt64();
                    if (id == Process.Id) {
                        long total = 0;
                        for (int thread = 0; thread < threads; thread++)
                            total += (uint)Marshal.ReadInt32(entry, 256 + thread * 80 + 64);
                        return total;
                    }
                    int next = Marshal.ReadInt32(entry, 0);
                    if (next == 0) return -1;
                    offset += next;
                }
            } finally { Marshal.FreeHGlobal(buffer); }
        }
    }

    public List<IntPtr> VisibleWindows() {
        var found = new List<IntPtr>();
        int self = Process.Id;
        EnumWindows(delegate (IntPtr window, IntPtr data) {
            int owner;
            GetWindowThreadProcessId(window, out owner);
            if (owner == self && IsWindowVisible(window)) found.Add(window);
            return true;
        }, IntPtr.Zero);
        return found;
    }

    public static int ForegroundProcess() {
        int owner;
        GetWindowThreadProcessId(GetForegroundWindow(), out owner);
        return owner;
    }

    // Asks every window of the process to close, then waits for it to exit.
    public bool Close(int milliseconds) {
        foreach (IntPtr window in VisibleWindows()) PostMessageW(window, 0x0010, IntPtr.Zero, IntPtr.Zero);
        if (Process.WaitForExit(milliseconds)) return true;
        Process.Kill();
        Process.WaitForExit();
        return false;
    }
}
'@

$exe = (Resolve-Path -LiteralPath $Executable).Path
$MiB = 1MB

function Set-Renderer {
    if ($Renderer -eq 'cpu') { $env:GLASSMERE_RENDERER = 'cpu' } else { Remove-Item Env:GLASSMERE_RENDERER -ErrorAction SilentlyContinue }
    if ($Renderer -eq 'gpu') { $env:WGPU_BACKEND = 'dx12' } else { Remove-Item Env:WGPU_BACKEND -ErrorAction SilentlyContinue }
    Remove-Item Env:GLASSMERE_MEMORY_TRACE -ErrorAction SilentlyContinue
}

# Starts the app, reads its startup stages until the first frame and checks
# that it did not take the foreground.
function Start-Probe([string]$Arguments) {
    $foreground = [Probe]::ForegroundProcess()
    # The child takes its variables when it starts; the shell that ran this
    # script keeps its own.
    $kept = @{}
    foreach ($name in 'GLASSMERE_STARTUP', 'GLASSMERE_RENDERER', 'WGPU_BACKEND', 'GLASSMERE_MEMORY_TRACE') {
        $kept[$name] = [Environment]::GetEnvironmentVariable($name)
    }
    try {
        Set-Renderer
        $env:GLASSMERE_STARTUP = '1'
        $probe = [Probe]::Start($exe, $Arguments)
    } finally {
        foreach ($name in $kept.Keys) { [Environment]::SetEnvironmentVariable($name, $kept[$name]) }
    }
    $stages = [ordered]@{}
    $at = 0.0
    while ($null -ne ($line = $probe.ReadLine([ref]$at))) {
        if ($line -match '^GLASSMERE_STARTUP (\w+)_ms=([\d.]+)') {
            $stages[$Matches[1]] = [double]$Matches[2]
            if ($Matches[1] -eq 'first_frame') { $stages['parent_first_frame'] = $at; break }
        }
    }
    if (-not $stages.Contains('first_frame')) {
        $probe.Close(5000) | Out-Null
        throw "No first frame reported: $($probe.ReadToEnd())"
    }
    Start-Sleep -Milliseconds 300
    $now = [Probe]::ForegroundProcess()
    if ($now -eq $probe.Process.Id -and $foreground -ne $probe.Process.Id) {
        $probe.Close(5000) | Out-Null
        throw 'The measured window took the foreground; stopping.'
    }
    [pscustomobject]@{ Probe = $probe; Stages = $stages }
}

# Dedicated and shared GPU memory of the process, from the GPU process
# memory counters (WMI names are not localized, unlike Get-Counter paths).
function Read-GpuMemory([int]$ProcessId) {
    $rows = Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUProcessMemory |
        Where-Object { $_.Name -like "pid_$($ProcessId)_*" }
    [pscustomobject]@{
        DedicatedMiB = [math]::Round((($rows | Measure-Object DedicatedUsage -Sum).Sum) / $MiB, 2)
        SharedMiB = [math]::Round((($rows | Measure-Object SharedUsage -Sum).Sum) / $MiB, 2)
    }
}

function Read-Memory($Probe) {
    $memory = $Probe.ReadMemory()
    [pscustomobject]@{
        PrivateWorkingSetMiB = [math]::Round($memory.PrivateWorkingSetSize.ToUInt64() / $MiB, 2)
        WorkingSetMiB = [math]::Round($memory.WorkingSetSize.ToUInt64() / $MiB, 2)
        PeakWorkingSetMiB = [math]::Round($memory.PeakWorkingSetSize.ToUInt64() / $MiB, 2)
        PrivateCommitMiB = [math]::Round($memory.PrivateUsage.ToUInt64() / $MiB, 2)
        PeakCommitMiB = [math]::Round($memory.PeakPagefileUsage.ToUInt64() / $MiB, 2)
    }
}

switch ($Mode) {
    'env' {
        $cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
        $os = Get-CimInstance Win32_OperatingSystem
        $gpus = Get-CimInstance Win32_VideoController
        $lines = @(
            "commit=$(git rev-parse HEAD)"
            "dirty=$([bool](git status --porcelain --untracked-files=no))"
            "rustc=$(rustc --version)"
            "os=$($os.Caption) $($os.Version) build $($os.BuildNumber)"
            "cpu=$($cpu.Name.Trim()) cores=$($cpu.NumberOfCores) threads=$($cpu.NumberOfLogicalProcessors)"
            "ram_gib=$([math]::Round($os.TotalVisibleMemorySize / 1MB, 1))"
            "power_plan=$((powercfg /getactivescheme) -replace '^.*\((.*)\)\s*$', '$1')"
        )
        foreach ($gpu in $gpus) {
            $lines += "gpu=$($gpu.Name) driver=$($gpu.DriverVersion) mode=$($gpu.CurrentHorizontalResolution)x$($gpu.CurrentVerticalResolution)@$($gpu.CurrentRefreshRate)Hz"
        }
        Add-Type -AssemblyName System.Windows.Forms
        foreach ($screen in [System.Windows.Forms.Screen]::AllScreens) {
            $lines += "screen=$($screen.DeviceName) bounds=$($screen.Bounds.Width)x$($screen.Bounds.Height) primary=$($screen.Primary)"
        }
        $lines += "cycle_rate_hz=$([math]::Round([Probe]::CycleRate(500)))"
        $lines | Set-Content -Encoding utf8 (Join-Path $Out 'environment.txt')
        $lines
    }
    'startup' {
        $file = Join-Path $Out "startup-$Renderer.csv"
        $rows = for ($run = 1; $run -le $Runs; $run++) {
            $started = Start-Probe ''
            $started.Probe.Close(5000) | Out-Null
            $row = [ordered]@{ run = $run; renderer = $Renderer }
            foreach ($stage in $started.Stages.Keys) { $row[$stage] = $started.Stages[$stage] }
            [pscustomobject]$row
            Start-Sleep -Milliseconds 1000
        }
        $rows | Export-Csv -NoTypeInformation -Encoding utf8 $file
        $rows | Format-Table -AutoSize | Out-String -Width 200
    }
    'idle' {
        $rate = [Probe]::CycleRate(500)
        $started = Start-Probe ''
        $probe = $started.Probe
        try {
            Start-Sleep -Seconds $SettleSeconds
            $settled = Read-Memory $probe
            $gpu = Read-GpuMemory $probe.Process.Id
            $probe.Process.Refresh()
            $cpuBefore = $probe.Process.TotalProcessorTime.TotalMilliseconds
            $cyclesBefore = $probe.Cycles()
            $switchesBefore = $probe.ContextSwitches()
            $watch = [System.Diagnostics.Stopwatch]::StartNew()
            Start-Sleep -Seconds $IdleSeconds
            $cyclesAfter = $probe.Cycles()
            $switchesAfter = $probe.ContextSwitches()
            $seconds = $watch.Elapsed.TotalSeconds
            $probe.Process.Refresh()
            $cpuAfter = $probe.Process.TotalProcessorTime.TotalMilliseconds
            $after = Read-Memory $probe
            $row = [pscustomobject]@{
                renderer = $Renderer
                settle_s = $SettleSeconds
                idle_s = [math]::Round($seconds, 2)
                first_frame_ms = $started.Stages['first_frame']
                private_ws_mib = $settled.PrivateWorkingSetMiB
                ws_mib = $settled.WorkingSetMiB
                peak_ws_mib = $settled.PeakWorkingSetMiB
                private_commit_mib = $settled.PrivateCommitMiB
                peak_commit_mib = $settled.PeakCommitMiB
                gpu_dedicated_mib = $gpu.DedicatedMiB
                gpu_shared_mib = $gpu.SharedMiB
                cpu_time_ms = [math]::Round($cpuAfter - $cpuBefore, 3)
                cpu_cycles = $cyclesAfter - $cyclesBefore
                cpu_percent_of_core = [math]::Round(100.0 * ($cyclesAfter - $cyclesBefore) / $rate / $seconds, 4)
                wakeups_per_s = [math]::Round(($switchesAfter - $switchesBefore) / $seconds, 3)
                private_ws_after_mib = $after.PrivateWorkingSetMiB
                private_commit_after_mib = $after.PrivateCommitMiB
                threads = $probe.Process.Threads.Count
            }
        } finally { $probe.Close(5000) | Out-Null }
        $row | Export-Csv -NoTypeInformation -Encoding utf8 -Append (Join-Path $Out "idle-$Renderer.csv")
        $row
    }
    'windows' {
        $rows = foreach ($count in $Windows) {
            $started = Start-Probe "--windows $count"
            $probe = $started.Probe
            try {
                $watch = [System.Diagnostics.Stopwatch]::StartNew()
                while ($probe.VisibleWindows().Count -lt $count -and $watch.ElapsedMilliseconds -lt 20000) { Start-Sleep -Milliseconds 20 }
                $shown = $probe.VisibleWindows().Count
                Start-Sleep -Seconds $SettleSeconds
                $memory = Read-Memory $probe
                $gpu = Read-GpuMemory $probe.Process.Id
                [pscustomobject]@{
                    renderer = $Renderer
                    windows = $count
                    shown = $shown
                    private_ws_mib = $memory.PrivateWorkingSetMiB
                    ws_mib = $memory.WorkingSetMiB
                    private_commit_mib = $memory.PrivateCommitMiB
                    gpu_dedicated_mib = $gpu.DedicatedMiB
                    gpu_shared_mib = $gpu.SharedMiB
                }
            } finally { $probe.Close(5000) | Out-Null }
            Start-Sleep -Milliseconds 1000
        }
        $rows | Export-Csv -NoTypeInformation -Encoding utf8 (Join-Path $Out "windows-$Renderer.csv")
        $rows | Format-Table -AutoSize | Out-String -Width 200
    }
}
