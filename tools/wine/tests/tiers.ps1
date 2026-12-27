# Modern .NET with everything that replaces running code: tiers, on-stack replacement, collections in all threads,
# methods made at run time and thrown away.
Add-Type -TypeDefinition @'
using System; using System.Collections.Generic; using System.Linq; using System.Reflection.Emit; using System.Threading; using System.Threading.Tasks; using System.Runtime.CompilerServices;
public static class Tiers {
  interface IShape { int Area(int n); }
  class A : IShape { public int Area(int n) => n; } class B : IShape { public int Area(int n) => n + 1; } class C : IShape { public int Area(int n) => n + 2; }
  [MethodImpl(MethodImplOptions.NoInlining)] static int Small(int i) => i ^ 1;
  [MethodImpl(MethodImplOptions.NoInlining)] static long Loop(int n) { long s = 0; for (int i = 0; i < n; i++) { s += Small(i); if ((i & 1023) == 0) s ^= i; } return s; }
  static T Same<T>(T x) => x;
  static Func<int,int> Make(int k) { var m = new DynamicMethod("m" + k, typeof(int), new[]{typeof(int)}); var g = m.GetILGenerator(); g.Emit(OpCodes.Ldarg_0); g.Emit(OpCodes.Ldc_I4, k); g.Emit(OpCodes.Add); g.Emit(OpCodes.Ret); return (Func<int,int>)m.CreateDelegate(typeof(Func<int,int>)); }
  static void Check(string name, bool ok) { Console.WriteLine((ok ? "ok: " : "FAILED: ") + name); if (!ok) Environment.Exit(1); }
  public static void Run(int rounds) {
    var clock = System.Diagnostics.Stopwatch.StartNew(); Console.WriteLine(".NET " + Environment.Version);
    long want = Loop(3000000); bool stop = false; int collections = 0, bad = 0;
    var gc = new Thread(() => { while (!Volatile.Read(ref stop)) { GC.Collect(collections % 3); collections++; Thread.Sleep(1); } }); gc.Start();
    for (int r = 0; r < rounds; r++) {
      Parallel.For(0, 32, new ParallelOptions { MaxDegreeOfParallelism = 8 }, t => {
        if (Loop(3000000) != want) Interlocked.Increment(ref bad);
        IShape[] s = { new A(), new B(), new C() }; long sum = 0; for (int i = 0; i < 300000; i++) sum += s[i % 3].Area(1); if (sum != 600000) Interlocked.Increment(ref bad);
        for (int k = 0; k < 40; k++) { var f = Make(k); for (int i = 0; i < 50; i++) if (f(i) != i + k) Interlocked.Increment(ref bad); }
        var l = Enumerable.Range(0, 20000).Select(x => new { x, y = Same(x.ToString()) }).Where(x => x.y.Length > 3).ToDictionary(x => x.x, x => x.y); if (l.Count != 19000) Interlocked.Increment(ref bad);
        try { if (t % 4 == 0) throw new InvalidOperationException("x"); } catch (InvalidOperationException) { }
      });
      Console.WriteLine("round " + r + " " + clock.ElapsedMilliseconds + " ms");
    }
    Volatile.Write(ref stop, true); gc.Join(); Check("results, " + collections + " collections", bad == 0);
    Console.WriteLine("result: PASSED, " + clock.ElapsedMilliseconds + " ms");
  }
}
'@
[Tiers]::Run([int]$args[0])
