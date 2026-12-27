// A program that works the way a Unity game on Mono generates a level: one thread places rooms from templates,
// tests them against the rooms that stand, and keeps the results in lists and dictionaries, while other managed
// threads exist that every garbage collection has to stop. The engine is host.c, reached through internal calls.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Text;
using System.Threading;

public struct Vec3
{
    public float x, y, z;
    public Vec3(float x, float y, float z) { this.x = x; this.y = y; this.z = z; }
    public static Vec3 operator +(Vec3 a, Vec3 b) { return new Vec3(a.x + b.x, a.y + b.y, a.z + b.z); }
    public static Vec3 operator -(Vec3 a, Vec3 b) { return new Vec3(a.x - b.x, a.y - b.y, a.z - b.z); }
    public static Vec3 operator *(Vec3 a, float s) { return new Vec3(a.x * s, a.y * s, a.z * s); }
    public float SqrMagnitude { get { return x * x + y * y + z * z; } }
    public float Magnitude { get { return (float)Math.Sqrt(x * x + y * y + z * z); } }
    public static float Dot(Vec3 a, Vec3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
    public static Vec3 Min(Vec3 a, Vec3 b) { return new Vec3(Math.Min(a.x, b.x), Math.Min(a.y, b.y), Math.Min(a.z, b.z)); }
    public static Vec3 Max(Vec3 a, Vec3 b) { return new Vec3(Math.Max(a.x, b.x), Math.Max(a.y, b.y), Math.Max(a.z, b.z)); }
}

public struct Quat
{
    public float x, y, z, w;
    public static Quat AngleY(float degrees)
    {
        double h = degrees * Math.PI / 360.0;
        return new Quat { x = 0, y = (float)Math.Sin(h), z = 0, w = (float)Math.Cos(h) };
    }
    public static Quat operator *(Quat a, Quat b)
    {
        return new Quat {
            x = a.w * b.x + a.x * b.w + a.y * b.z - a.z * b.y, y = a.w * b.y + a.y * b.w + a.z * b.x - a.x * b.z,
            z = a.w * b.z + a.z * b.w + a.x * b.y - a.y * b.x, w = a.w * b.w - a.x * b.x - a.y * b.y - a.z * b.z };
    }
    public Vec3 Rotate(Vec3 v)
    {
        float x2 = x * 2, y2 = y * 2, z2 = z * 2, xx = x * x2, yy = y * y2, zz = z * z2;
        float xy = x * y2, xz = x * z2, yz = y * z2, wx = w * x2, wy = w * y2, wz = w * z2;
        return new Vec3((1 - (yy + zz)) * v.x + (xy - wz) * v.y + (xz + wy) * v.z,
                        (xy + wz) * v.x + (1 - (xx + zz)) * v.y + (yz - wx) * v.z,
                        (xz - wy) * v.x + (yz + wx) * v.y + (1 - (xx + yy)) * v.z);
    }
}

public struct Box
{
    public Vec3 min, max;
    public bool Intersects(Box o)
    {
        return min.x < o.max.x && max.x > o.min.x && min.y < o.max.y && max.y > o.min.y && min.z < o.max.z && max.z > o.min.z;
    }
    public void Encapsulate(Vec3 p) { min = Vec3.Min(min, p); max = Vec3.Max(max, p); }
}

public static class Engine
{
    // What the engine does for a script: each is a call into x86 code that takes a lock and touches its own memory.
    [MethodImpl(MethodImplOptions.InternalCall)] public static extern IntPtr Instantiate(int template, float x, float y, float z);
    [MethodImpl(MethodImplOptions.InternalCall)] public static extern void SetTransform(IntPtr obj, ref Vec3 position, ref Quat rotation);
    [MethodImpl(MethodImplOptions.InternalCall)] public static extern void GetPosition(IntPtr obj, out Vec3 position);
    [MethodImpl(MethodImplOptions.InternalCall)] public static extern int OverlapBox(ref Box box);
    [MethodImpl(MethodImplOptions.InternalCall)] public static extern void Destroy(IntPtr obj);
    [MethodImpl(MethodImplOptions.InternalCall)] public static extern int FrameCount();
}

public interface IWeighted { float Weight { get; } }

public class Doorway
{
    public Vec3 localPosition; public float localAngle; public Room room; public Doorway connected; public int socket;
}

public abstract class Template : IWeighted
{
    public int id; public string name; public Vec3 size; public Doorway[] doorways; public float weight;
    public float Weight { get { return weight; } }
    public abstract float Cost(int depth);
    public virtual bool Allows(Template next) { return true; }
}
public sealed class Corridor : Template
{
    public override float Cost(int depth) { return 1f + depth * 0.01f; }
}
public sealed class Hall : Template
{
    public override float Cost(int depth) { return 3f + (float)Math.Sqrt(depth); }
    public override bool Allows(Template next) { return !(next is Hall) || next.id % 3 != id % 3; }
}
public sealed class Stairs : Template
{
    public override float Cost(int depth) { return depth < 3 ? 100f : 2f; }
    public override bool Allows(Template next) { return !(next is Stairs); }
}

public class Room
{
    public Template template; public Vec3 position; public Quat rotation; public Box bounds; public IntPtr handle;
    public List<Doorway> doorways = new List<Doorway>(); public int depth; public string name; public Room parent;
    public Dictionary<string, object> tags;
}

public sealed class Generator
{
    readonly Random random; readonly List<Template> templates = new List<Template>();
    readonly List<Room> rooms = new List<Room>(); readonly List<Doorway> open = new List<Doorway>();
    readonly Dictionary<long, List<Room>> grid = new Dictionary<long, List<Room>>();
    readonly Dictionary<string, Room> byName = new Dictionary<string, Room>();
    public int tests, placed, rejected; public double checksum;

    public Generator(int seed)
    {
        random = new Random(seed);
        for (int i = 0; i < 24; i++)
        {
            Template t = i % 3 == 0 ? (Template)new Corridor() : i % 3 == 1 ? (Template)new Hall() : new Stairs();
            t.id = i; t.name = t.GetType().Name + i; t.weight = 1f + (float)random.NextDouble() * 4f;
            t.size = new Vec3(4 + random.Next(4) * 4, 4 + (i % 3 == 2 ? 4 : 0), 4 + random.Next(6) * 4);
            int n = 2 + random.Next(3); t.doorways = new Doorway[n];
            for (int k = 0; k < n; k++)
            {
                float angle = 90f * ((k + random.Next(2)) % 4);
                Vec3 dir = Quat.AngleY(angle).Rotate(new Vec3(0, 0, 1));
                t.doorways[k] = new Doorway {
                    localPosition = new Vec3(dir.x * t.size.x * 0.5f, i % 3 == 2 && k > 0 ? 4 : 0, dir.z * t.size.z * 0.5f),
                    localAngle = angle, socket = random.Next(2) };
            }
            templates.Add(t);
        }
    }

    static long Cell(int x, int y, int z) { return ((long)(x & 0x1fffff) << 42) | ((long)(y & 0x1fffff) << 21) | (long)(z & 0x1fffff); }

    T Pick<T>(IEnumerable<T> from) where T : class, IWeighted
    {
        // As generators do: a shuffled, filtered copy for every choice.
        List<T> list = from.OrderBy(t => random.NextDouble()).ToList();
        float total = 0; foreach (T t in list) total += t.Weight;
        float at = (float)random.NextDouble() * total;
        foreach (T t in list) { at -= t.Weight; if (at <= 0) return t; }
        return list.Count > 0 ? list[list.Count - 1] : null;
    }

    bool Free(ref Box box, Room except)
    {
        int x0 = (int)Math.Floor(box.min.x / 16), x1 = (int)Math.Floor(box.max.x / 16);
        int y0 = (int)Math.Floor(box.min.y / 16), y1 = (int)Math.Floor(box.max.y / 16);
        int z0 = (int)Math.Floor(box.min.z / 16), z1 = (int)Math.Floor(box.max.z / 16);
        for (int x = x0; x <= x1; x++) for (int y = y0; y <= y1; y++) for (int z = z0; z <= z1; z++)
        {
            List<Room> cell;
            if (!grid.TryGetValue(Cell(x, y, z), out cell)) continue;
            for (int i = 0; i < cell.Count; i++) { tests++; if (cell[i] != except && cell[i].bounds.Intersects(box)) return false; }
        }
        return Engine.OverlapBox(ref box) == 0;
    }

    Room Place(Template t, Vec3 position, Quat rotation, Room parent)
    {
        Vec3 half = t.size * 0.5f; Box box = new Box { min = position, max = position };
        for (int i = 0; i < 8; i++)
        {
            Vec3 corner = new Vec3((i & 1) == 0 ? -half.x : half.x, (i & 2) == 0 ? 0 : t.size.y, (i & 4) == 0 ? -half.z : half.z);
            box.Encapsulate(position + rotation.Rotate(corner));
        }
        box.min = box.min + new Vec3(0.05f, 0.05f, 0.05f); box.max = box.max - new Vec3(0.05f, 0.05f, 0.05f);
        if (!Free(ref box, parent)) { rejected++; return null; }
        Room room = new Room { template = t, position = position, rotation = rotation, bounds = box, parent = parent,
                               depth = parent == null ? 0 : parent.depth + 1 };
        room.name = t.name + " (" + rooms.Count.ToString() + ")";
        room.handle = Engine.Instantiate(t.id, position.x, position.y, position.z);
        Engine.SetTransform(room.handle, ref position, ref rotation);
        room.tags = new Dictionary<string, object> { { "depth", room.depth }, { "template", t }, { "cost", t.Cost(room.depth) } };
        foreach (Doorway d in t.doorways)
        {
            Doorway copy = new Doorway { localPosition = d.localPosition, localAngle = d.localAngle, room = room, socket = d.socket };
            room.doorways.Add(copy); open.Add(copy);
        }
        int x0 = (int)Math.Floor(box.min.x / 16), x1 = (int)Math.Floor(box.max.x / 16);
        int y0 = (int)Math.Floor(box.min.y / 16), y1 = (int)Math.Floor(box.max.y / 16);
        int z0 = (int)Math.Floor(box.min.z / 16), z1 = (int)Math.Floor(box.max.z / 16);
        for (int x = x0; x <= x1; x++) for (int y = y0; y <= y1; y++) for (int z = z0; z <= z1; z++)
        {
            List<Room> cell; long key = Cell(x, y, z);
            if (!grid.TryGetValue(key, out cell)) grid[key] = cell = new List<Room>();
            cell.Add(room);
        }
        rooms.Add(room); byName[room.name] = room; placed++;
        return room;
    }

    public void Run(int count)
    {
        Place(templates[1], new Vec3(0, 0, 0), Quat.AngleY(0), null);
        int attempts = 0;
        while (rooms.Count < count && attempts++ < count * 40)
        {
            if (open.Count == 0)
            {
                // A dead end: start another wing far from the others.
                Place(templates[1 + 3 * random.Next(8)], new Vec3(rooms.Count * 64f, 0, 4096f), Quat.AngleY(0), null);
                continue;
            }
            int index = random.Next(open.Count); Doorway from = open[index];
            Template t = Pick(templates.Where(c => from.room.template.Allows(c) && c.Cost(from.room.depth) < 50f));
            if (t == null) continue;
            Doorway to = t.doorways.OrderBy(d => random.Next()).FirstOrDefault(d => d.socket == from.socket) ?? t.doorways[0];
            Quat fromRotation = from.room.rotation * Quat.AngleY(from.localAngle);
            Quat rotation = fromRotation * Quat.AngleY(180f - to.localAngle);
            Vec3 door = from.room.position + from.room.rotation.Rotate(from.localPosition);
            Vec3 position = door - rotation.Rotate(to.localPosition);
            Room room = Place(t, position, rotation, from.room);
            if (room == null) { if (random.Next(4) == 0) open.RemoveAt(index); continue; }
            open.Remove(from);
            Doorway back = room.doorways.OrderBy(d => (d.localPosition - to.localPosition).SqrMagnitude).First();
            back.connected = from; from.connected = back; open.Remove(back);
        }
        // What follows a layout: distances from the start, the far rooms, a report.
        Dictionary<Room, int> distance = new Dictionary<Room, int>(); Queue<Room> queue = new Queue<Room>();
        distance[rooms[0]] = 0; queue.Enqueue(rooms[0]);
        while (queue.Count > 0)
        {
            Room r = queue.Dequeue();
            foreach (Doorway d in r.doorways)
                if (d.connected != null && !distance.ContainsKey(d.connected.room)) { distance[d.connected.room] = distance[r] + 1; queue.Enqueue(d.connected.room); }
        }
        List<Room> far = rooms.Where(r => distance.ContainsKey(r)).OrderByDescending(r => distance[r]).ThenBy(r => r.position.Magnitude).Take(16).ToList();
        HashSet<string> seen = new HashSet<string>(); StringBuilder report = new StringBuilder();
        foreach (Room r in rooms)
        {
            Vec3 p; Engine.GetPosition(r.handle, out p); checksum += p.x + p.y * 3 + p.z * 7 + r.bounds.max.x;
            if (seen.Add(r.template.name)) report.Append(r.template.name).Append(':').Append(r.depth).Append(' ');
            object cost; if (r.tags.TryGetValue("cost", out cost)) checksum += (float)cost;
        }
        foreach (Room r in far) { checksum += distance[r]; report.AppendFormat("{0}={1:F1} ", r.name, r.position.Magnitude); }
        checksum += report.Length + byName.Count + Engine.FrameCount() * 0;
        foreach (Room r in rooms) Engine.Destroy(r.handle);
    }
}

public static class Program
{
    static volatile bool stop; static long background; static object world;

    sealed class Thing { public Thing next, other; public object[] parts; public string name; public Vec3 position; }

    // What a loaded game keeps alive, and every collection has to walk through.
    static object Retain(int count)
    {
        Random r = new Random(7); Thing[] all = new Thing[count]; Dictionary<string, Thing> index = new Dictionary<string, Thing>();
        for (int i = 0; i < count; i++)
        {
            Thing t = all[i] = new Thing { name = (i % 16 == 0) ? "thing" + i : null, position = new Vec3(i, i * 0.5f, -i) };
            if (i > 0) { t.next = all[i - 1]; t.other = all[r.Next(i)]; }
            if (i % 8 == 0) t.parts = new object[] { t, all[r.Next(i + 1)], new int[12], (double)i };
            if (t.name != null) index[t.name] = t;
        }
        return new object[] { all, index };
    }

    // Called by the host. Returns a checksum that is the same on every runtime.
    public static double Run(int levels, int rooms, int threads, int retain)
    {
        world = Retain(retain);
        List<Thread> others = new List<Thread>();
        for (int i = 0; i < threads; i++)
        {
            int kind = i; Thread t = new Thread(() =>
            {
                object gate = new object(); Random r = new Random(kind); List<byte[]> keep = new List<byte[]>();
                while (!stop)
                {
                    if (kind % 2 == 0) lock (gate) Monitor.Wait(gate, 1);
                    else { double s = 0; for (int k = 0; k < 20000; k++) s += Math.Sqrt(k + r.Next(8)); keep.Add(new byte[256]); if (keep.Count > 64) keep.Clear(); Thread.Sleep(2); }
                    Interlocked.Increment(ref background);
                }
            });
            t.IsBackground = true; t.Start(); others.Add(t);
        }
        double checksum = 0; double[] ms = new double[levels];
        for (int level = 0; level < levels; level++)
        {
            int collections = GC.CollectionCount(0); Stopwatch watch = Stopwatch.StartNew();
            Generator g = new Generator(1000 + level); g.Run(rooms);
            ms[level] = watch.Elapsed.TotalMilliseconds; checksum += g.checksum + g.placed * 31 + g.rejected * 17 + g.tests;
            Console.WriteLine("level {0,2}: {1,8:F1} ms, {2} rooms, {3} rejected, {4} box tests, {5} collections",
                              level, ms[level], g.placed, g.rejected, g.tests, GC.CollectionCount(0) - collections);
        }
        stop = true; foreach (Thread t in others) t.Join();
        double[] sorted = ms.Skip(Math.Min(2, levels - 1)).OrderBy(v => v).ToArray();
        Console.WriteLine("levels after the first two: min {0:F1} ms, median {1:F1} ms, max {2:F1} ms; first {3:F1} ms",
                          sorted[0], sorted[sorted.Length / 2], sorted[sorted.Length - 1], ms[0]);
        return checksum;
    }

    // What a level start adds to the steady state: code that runs for the first time. Called by the host with "jit".
    // 1. Mono compiles every method of an assembly (the game's own scripts: read, never run).
    // 2. Methods made here, as different from each other as scripts are, are compiled, then called for the first time,
    //    which is when the translator sees their code, then called again.
    [MethodImpl(MethodImplOptions.NoInlining)] public static int JitHelper(int a, int b) { return a * 7 + (b >> 3); }
    public static void Jit(string assemblyPath, int count)
    {
        if (!string.IsNullOrEmpty(assemblyPath))
        {
            System.Reflection.Assembly assembly = System.Reflection.Assembly.LoadFrom(assemblyPath);
            Type[] types;
            try { types = assembly.GetTypes(); }
            catch (System.Reflection.ReflectionTypeLoadException e) { types = e.Types; }
            int compiled = 0, refused = 0; Stopwatch watch = Stopwatch.StartNew();
            const System.Reflection.BindingFlags all = System.Reflection.BindingFlags.Public | System.Reflection.BindingFlags.NonPublic |
                System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.Static | System.Reflection.BindingFlags.DeclaredOnly;
            foreach (Type type in types)
            {
                if (type == null || type.ContainsGenericParameters) continue;
                System.Reflection.MethodBase[] methods;
                try { methods = type.GetMethods(all).Cast<System.Reflection.MethodBase>().Concat(type.GetConstructors(all)).ToArray(); }
                catch (Exception) { refused++; continue; }
                foreach (System.Reflection.MethodBase method in methods)
                {
                    if (method.IsAbstract || method.ContainsGenericParameters || method.GetMethodBody() == null) continue;
                    try { method.MethodHandle.GetFunctionPointer(); compiled++; }
                    catch (Exception) { refused++; }
                }
            }
            double ms = watch.Elapsed.TotalMilliseconds;
            Console.WriteLine("compiled {0} methods of {1} in {2:F0} ms: {3:F1} us each ({4} refused)",
                              compiled, System.IO.Path.GetFileName(assemblyPath), ms, ms * 1000 / Math.Max(compiled, 1), refused);
        }

        System.Reflection.MethodInfo helper = typeof(Program).GetMethod("JitHelper"), sqrt = typeof(Math).GetMethod("Sqrt");
        Func<int, int>[] made = new Func<int, int>[count];
        Stopwatch w = Stopwatch.StartNew();
        for (int m = 0; m < count; m++)
        {
            var method = new System.Reflection.Emit.DynamicMethod("m" + m, typeof(int), new[] { typeof(int) }, typeof(Program).Module, true);
            var il = method.GetILGenerator();
            il.DeclareLocal(typeof(int)); il.DeclareLocal(typeof(int));
            il.Emit(System.Reflection.Emit.OpCodes.Ldc_I4, m * 2654435 + 1); il.Emit(System.Reflection.Emit.OpCodes.Stloc_0);
            for (int r = 0; r <= m % 8; r++)
            {
                var body = il.DefineLabel(); var check = il.DefineLabel(); var skip = il.DefineLabel();
                il.Emit(System.Reflection.Emit.OpCodes.Ldc_I4_0); il.Emit(System.Reflection.Emit.OpCodes.Stloc_1);
                il.Emit(System.Reflection.Emit.OpCodes.Br, check);
                il.MarkLabel(body);
                il.Emit(System.Reflection.Emit.OpCodes.Ldloc_0); il.Emit(System.Reflection.Emit.OpCodes.Ldc_I4, 31 + r); il.Emit(System.Reflection.Emit.OpCodes.Mul);
                il.Emit(System.Reflection.Emit.OpCodes.Ldloc_1); il.Emit(System.Reflection.Emit.OpCodes.Ldloc_0);
                il.Emit(System.Reflection.Emit.OpCodes.Call, helper); il.Emit(System.Reflection.Emit.OpCodes.Add); il.Emit(System.Reflection.Emit.OpCodes.Stloc_0);
                il.Emit(System.Reflection.Emit.OpCodes.Ldloc_0); il.Emit(System.Reflection.Emit.OpCodes.Ldc_I4_1); il.Emit(System.Reflection.Emit.OpCodes.And);
                il.Emit(System.Reflection.Emit.OpCodes.Brtrue, skip);
                il.Emit(System.Reflection.Emit.OpCodes.Ldloc_0); il.Emit(System.Reflection.Emit.OpCodes.Ldc_I4, m + r * 977); il.Emit(System.Reflection.Emit.OpCodes.Xor);
                il.Emit(System.Reflection.Emit.OpCodes.Stloc_0);
                il.MarkLabel(skip);
                il.Emit(System.Reflection.Emit.OpCodes.Ldloc_1); il.Emit(System.Reflection.Emit.OpCodes.Ldc_I4_1); il.Emit(System.Reflection.Emit.OpCodes.Add);
                il.Emit(System.Reflection.Emit.OpCodes.Stloc_1);
                il.MarkLabel(check);
                il.Emit(System.Reflection.Emit.OpCodes.Ldloc_1); il.Emit(System.Reflection.Emit.OpCodes.Ldarg_0); il.Emit(System.Reflection.Emit.OpCodes.Blt, body);
            }
            il.Emit(System.Reflection.Emit.OpCodes.Ldloc_0); il.Emit(System.Reflection.Emit.OpCodes.Ldarg_0); il.Emit(System.Reflection.Emit.OpCodes.Conv_R8);
            il.Emit(System.Reflection.Emit.OpCodes.Call, sqrt); il.Emit(System.Reflection.Emit.OpCodes.Conv_I4); il.Emit(System.Reflection.Emit.OpCodes.Add);
            il.Emit(System.Reflection.Emit.OpCodes.Ret);
            made[m] = (Func<int, int>)method.CreateDelegate(typeof(Func<int, int>));
        }
        double create = w.Elapsed.TotalMilliseconds; long sum = 0;
        // Marks for a profiler: the first calls are what a game pays when it enters new code
        Console.WriteLine("first calls begin"); Console.Out.Flush();
        w = Stopwatch.StartNew(); for (int m = 0; m < count; m++) sum += made[m](3);
        double first = w.Elapsed.TotalMilliseconds;
        Console.WriteLine("first calls end"); Console.Out.Flush();
        w = Stopwatch.StartNew(); for (int m = 0; m < count; m++) sum -= made[m](3);
        double second = w.Elapsed.TotalMilliseconds;
        w = Stopwatch.StartNew(); for (int m = 0; m < count; m++) sum += made[m](3);
        double third = w.Elapsed.TotalMilliseconds;
        Console.WriteLine("{0} new methods: made and compiled in {1:F0} ms ({2:F1} us each), first calls {3:F1} ms ({4:F1} us each), " +
                          "second calls {5:F2} ms, third calls {6:F2} ms ({7:F0} ns each), check {8}",
                          count, create, create * 1000 / count, first, first * 1000 / count, second, third, third * 1e6 / count, sum);
    }

    // The primitives of Mono, one at a time: ns for each, the best of 7 rounds. Called by the host with "micro".
    sealed class Node { public Node next; public int value; public object slot; }
    interface IShape { float Area(); }
    abstract class Shape : IShape { public abstract float Area(); public virtual int Sides() { return 0; } }
    sealed class Square : Shape { public float a = 2; public override float Area() { return a * a; } public override int Sides() { return 4; } }
    sealed class Circle : Shape { public float r = 1; public override float Area() { return 3.14159f * r * r; } public override int Sides() { return 1; } }
    sealed class Triangle : Shape { public float b = 3, h = 2; public override float Area() { return 0.5f * b * h; } public override int Sides() { return 3; } }
    static double sinkD; static float sinkF; static long sinkL; static object sinkO;
    [MethodImpl(MethodImplOptions.NoInlining)] static int Add(int a, int b) { return a + b; }

    static void Time(string name, int count, Action<int> body)
    {
        body(count / 10 + 1); double best = double.MaxValue;
        for (int round = 0; round < 7; round++)
        {
            Stopwatch w = Stopwatch.StartNew(); body(count); double ns = w.Elapsed.TotalMilliseconds * 1e6 / count;
            if (ns < best) best = ns;
        }
        Console.WriteLine("{0,-44} {1,9:F2} ns", name, best);
    }

    public static double Micro(int scale)
    {
        int n = 200000 * scale;
        Shape[] shapes = new Shape[256]; Random r = new Random(1);
        for (int i = 0; i < shapes.Length; i++) { int k = r.Next(3); shapes[i] = k == 0 ? (Shape)new Square() : k == 1 ? (Shape)new Circle() : new Triangle(); }
        Shape[] same = new Shape[256]; for (int i = 0; i < same.Length; i++) same[i] = new Square();
        IShape[] ishapes = shapes; Dictionary<int, int> ints = new Dictionary<int, int>(); Dictionary<string, int> strings = new Dictionary<string, int>();
        string[] keys = new string[1024]; for (int i = 0; i < 1024; i++) { ints[i * 7] = i; keys[i] = "key" + i; strings[keys[i]] = i; }
        Node[] nodes = new Node[4096]; for (int i = 0; i < nodes.Length; i++) nodes[i] = new Node { value = i };
        for (int i = 0; i < nodes.Length; i++) nodes[i].next = nodes[(i * 1237 + 1) & 4095];
        float[] floats = new float[4096]; for (int i = 0; i < floats.Length; i++) floats[i] = i * 0.37f;
        object gate = new object(); Func<int, int> twice = v => v * 2; List<int> list = new List<int>();

        Time("empty loop", n * 4, c => { int s = 0; for (int i = 0; i < c; i++) s += i; sinkL = s; });
        Time("static call", n * 4, c => { int s = 0; for (int i = 0; i < c; i++) s = Add(s, i); sinkL = s; });
        Time("virtual call, one type", n * 4, c => { float s = 0; for (int i = 0; i < c; i++) s += same[i & 255].Area(); sinkF = s; });
        Time("virtual call, three types", n * 4, c => { float s = 0; for (int i = 0; i < c; i++) s += shapes[i & 255].Area(); sinkF = s; });
        Time("interface call, three types", n * 4, c => { float s = 0; for (int i = 0; i < c; i++) s += ishapes[i & 255].Area(); sinkF = s; });
        Time("delegate call", n * 4, c => { int s = 0; for (int i = 0; i < c; i++) s += twice(i); sinkL = s; });
        Time("type check (is)", n * 4, c => { int s = 0; for (int i = 0; i < c; i++) if (shapes[i & 255] is Circle) s++; sinkL = s; });
        Time("float: multiply and add", n * 4, c => { float s = 0; for (int i = 0; i < c; i++) s = s * 0.999f + floats[i & 4095]; sinkF = s; });
        Time("double: divide", n * 4, c => { double s = 1; for (int i = 1; i < c; i++) s = s / 1.0001 + 1.0 / i; sinkD = s; });
        Time("Math.Sqrt", n * 2, c => { double s = 0; for (int i = 0; i < c; i++) s += Math.Sqrt(i); sinkD = s; });
        Time("(float)Math.Sqrt(float): Vector3.magnitude", n * 2, c => { float s = 0; for (int i = 0; i < c; i++) { float f = floats[i & 4095]; s += (float)Math.Sqrt(f * f + 1f); } sinkF = s; });
        Time("Math.Abs(double)", n * 2, c => { double s = 0; for (int i = 0; i < c; i++) s += Math.Abs(1000.5 - i); sinkD = s; });
        Time("Math.Sin", n, c => { double s = 0; for (int i = 0; i < c; i++) s += Math.Sin(i * 0.001); sinkD = s; });
        Time("Math.Floor", n * 2, c => { double s = 0; for (int i = 0; i < c; i++) s += Math.Floor(i * 0.37); sinkD = s; });
        Time("Math.Min/Max(float)", n * 2, c => { float s = 0; for (int i = 0; i < c; i++) s += Math.Max(0.5f, Math.Min(floats[i & 4095], 700f)); sinkF = s; });
        Time("(int)double", n * 4, c => { int s = 0; double d = 0.5; for (int i = 0; i < c; i++) { s += (int)d; d += 0.75; } sinkL = s; });
        Time("(double)ulong", n * 2, c => { double s = 0; ulong u = 1; for (int i = 0; i < c; i++) { s += (double)u; u += 12345; } sinkD = s; });
        Time("long: divide and remainder", n * 2, c => { long s = 0; for (int i = 1; i < c; i++) s += (123456789L + i) / i + i % 7; sinkL = s; });
        Time("new small object", n * 2, c => { object o = null; for (int i = 0; i < c; i++) o = new Node(); sinkO = o; });
        Time("new float[16]", n, c => { object o = null; for (int i = 0; i < c; i++) o = new float[16]; sinkO = o; });
        Time("store a reference (write barrier)", n * 4, c => { Node a = nodes[0], b = nodes[1]; for (int i = 0; i < c; i++) a.slot = (i & 1) == 0 ? a : b; });
        Time("store into object[]", n * 4, c => { object[] a = new object[16]; for (int i = 0; i < c; i++) a[i & 15] = gate; });
        Time("follow references", n * 4, c => { Node p = nodes[0]; int s = 0; for (int i = 0; i < c; i++) { s += p.value; p = p.next; } sinkL = s; });
        Time("Dictionary<int,int> lookup", n * 2, c => { int s = 0, v; for (int i = 0; i < c; i++) if (ints.TryGetValue((i & 1023) * 7, out v)) s += v; sinkL = s; });
        Time("Dictionary<string,int> lookup", n, c => { int s = 0, v; for (int i = 0; i < c; i++) if (strings.TryGetValue(keys[i & 1023], out v)) s += v; sinkL = s; });
        Time("List<int>: add, then clear at 1024", n * 2, c => { for (int i = 0; i < c; i++) { list.Add(i); if (list.Count == 1024) list.Clear(); } });
        Time("foreach over List<int> of 1024", n / 256, c => { long s = 0; for (int i = 0; i < c; i++) foreach (int v in list) s += v; sinkL = s; });
        Time("lock and unlock", n * 2, c => { int s = 0; for (int i = 0; i < c; i++) lock (gate) s++; sinkL = s; });
        Time("string concat with an int", n / 2, c => { string t = null; for (int i = 0; i < c; i++) t = "room " + i; sinkO = t; });
        Time("box an int, unbox it", n * 2, c => { long s = 0; for (int i = 0; i < c; i++) { object o = i; s += (int)o; } sinkL = s; });
        Time("Array.Copy of 64 floats", n, c => { float[] to = new float[64]; for (int i = 0; i < c; i++) Array.Copy(floats, i & 1023, to, 0, 64); sinkF = to[3]; });
        Time("struct math: Quat.Rotate", n * 2, c => { Quat q = Quat.AngleY(30); Vec3 v = new Vec3(1, 2, 3); for (int i = 0; i < c; i++) v = q.Rotate(v); sinkF = v.x; });
        Time("try/finally", n * 4, c => { int s = 0; for (int i = 0; i < c; i++) { try { s += i; } finally { s ^= 1; } } sinkL = s; });
        Time("throw and catch", n / 200, c => { int s = 0; for (int i = 0; i < c; i++) { try { throw new InvalidOperationException(); } catch (InvalidOperationException) { s++; } } sinkL = s; });
        Time("null check that faults", n / 200, c => { int s = 0; Node none = null; for (int i = 0; i < c; i++) { try { s += none.value; } catch (NullReferenceException) { s++; } } sinkL = s; });
        Time("engine call: GetPosition", n * 2, c => { Vec3 p; IntPtr o = Engine.Instantiate(1, 1, 2, 3); float s = 0; for (int i = 0; i < c; i++) { Engine.GetPosition(o, out p); s += p.x; } sinkF = s; Engine.Destroy(o); });
        Time("engine call: SetTransform (lock)", n * 2, c => { Vec3 p = new Vec3(1, 2, 3); Quat q = Quat.AngleY(45); IntPtr o = Engine.Instantiate(1, 1, 2, 3); for (int i = 0; i < c; i++) Engine.SetTransform(o, ref p, ref q); Engine.Destroy(o); });
        Time("engine call: Instantiate and Destroy", n / 2, c => { for (int i = 0; i < c; i++) Engine.Destroy(Engine.Instantiate(i & 7, 1, 2, 3)); });
        Time("Stopwatch.GetTimestamp", n * 2, c => { long s = 0; for (int i = 0; i < c; i++) s += Stopwatch.GetTimestamp(); sinkL = s; });
        Time("Environment.TickCount", n * 2, c => { long s = 0; for (int i = 0; i < c; i++) s += Environment.TickCount; sinkL = s; });
        Time("GC.Collect with a small heap", 20, c => { for (int i = 0; i < c; i++) GC.Collect(); });
        return sinkD + sinkF + sinkL;
    }
}
