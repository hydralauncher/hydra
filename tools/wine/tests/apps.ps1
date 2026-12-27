# Runs in PowerShell, so on .NET with its JIT and garbage collector.
$ErrorActionPreference = 'Stop'
$bad = 0
function Check($name, $ok, $text) { "$(if ($ok) {'ok  '} else {'FAIL'}) $name  $text"; if (-not $ok) { $script:bad++ } }
Check 'runtime' ([Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture -eq 'X64') `
  "PowerShell $($PSVersionTable.PSVersion), $([Runtime.InteropServices.RuntimeInformation]::FrameworkDescription), process $([Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture), CPUs $([Environment]::ProcessorCount)"
$sum = (1..64 | ForEach-Object -Parallel { $s = [long]0; for ($i = 0; $i -lt 200000; $i++) { $s += $i % 7 }; $s } -ThrottleLimit 14 | Measure-Object -Sum).Sum
Check 'parallel' ($sum -eq 64 * 599994) "64 jobs, sum $sum"
Add-Type 'public static class T { public static long Primes(int n) { long c = 0; System.Threading.Tasks.Parallel.For(2, n, i => { for (int j = 2; (long)j * j <= i; j++) if (i % j == 0) return; System.Threading.Interlocked.Increment(ref c); }); return c; } }'
Check 'compiled C#' ([T]::Primes(2000000) -eq 148933) 'primes below 2000000 on all threads'
$lists = for ($i = 0; $i -lt 300; $i++) { , [byte[]]::new(1MB) }; $lists = $null; [GC]::Collect(); [GC]::WaitForPendingFinalizers()
Check 'gc' ([GC]::CollectionCount(2) -gt 0) "$([GC]::CollectionCount(0))/$([GC]::CollectionCount(1))/$([GC]::CollectionCount(2)) collections"
$caught = 0; for ($i = 0; $i -lt 2000; $i++) { try { [void][int]::Parse('x') } catch { $caught++ } }
try { [void](1 / 0) } catch [DivideByZeroException], [Management.Automation.RuntimeException] { $caught++ }
Check 'exceptions' ($caught -eq 2001) "$caught caught"
Check 'sha256' ((Get-FileHash -Algorithm SHA256 $env:HYDRA_FILE).Hash -eq $env:HYDRA_HASH) 'of a file, against the hash from macOS'
Check 'https' ((Invoke-WebRequest https://example.com -TimeoutSec 20).StatusCode -eq 200) 'example.com'
$refused = $false; try { Invoke-WebRequest https://self-signed.badssl.com -TimeoutSec 20 | Out-Null } catch { $refused = "$_" }
Check 'bad certificate' ($refused -match 'SSL|certificate') "$refused"
"$(if ($bad) {'FAILED'} else {'PASSED'}): $bad failures"
exit $bad
