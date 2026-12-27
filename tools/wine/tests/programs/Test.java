// The JVM: compiler threads, garbage collectors, null checks by fault, stack overflows, NIO, Swing without a screen
import java.nio.file.*; import java.util.*; import java.util.concurrent.*; import java.util.stream.*;
public class Test {
  static int depth(int n) { return depth(n + 1) + 1; }
  static class Node { int x; Node next; }
  static int sum(Node n) { return n.x + n.next.x; }
  public static void main(String[] a) throws Exception {
    System.out.println(System.getProperty("java.vm.name") + " " + System.getProperty("java.vm.version") + " " + System.getProperty("os.arch") + " " + Runtime.getRuntime().maxMemory() / 1048576 + " MB");
    long t = System.nanoTime(); if (LongStream.range(0, 200_000_000L).parallel().filter(i -> i % 7 == 3).count() != 28571429L) throw new Error("streams"); System.out.println("ok: JIT and parallel streams");
    Node n = new Node(); n.next = new Node(); for (int i = 0; i < 2_000_000; i++) sum(n); n.next = null; int caught = 0; for (int i = 0; i < 2000; i++) try { sum(n); } catch (NullPointerException e) { caught++; } if (caught != 2000) throw new Error("null checks"); System.out.println("ok: null checks");
    for (int i = 0; i < 5; i++) try { depth(0); throw new Error("no overflow"); } catch (StackOverflowError e) { } System.out.println("ok: stack overflows");
    ExecutorService pool = Executors.newFixedThreadPool(16); List<Future<Integer>> l = new ArrayList<>(); for (int i = 0; i < 64; i++) l.add(pool.submit(() -> { Map<Integer, byte[]> m = new HashMap<>(); for (int k = 0; k < 200000; k++) m.put(k % 500, new byte[200]); return m.size(); })); for (Future<Integer> f : l) if (f.get() != 500) throw new Error("garbage"); pool.shutdown(); System.out.println("ok: garbage collection on 16 threads");
    Path p = Files.createTempFile("ö", "x"); Files.write(p, new byte[1 << 20]); try (var c = java.nio.channels.FileChannel.open(p)) { if (c.map(java.nio.channels.FileChannel.MapMode.READ_ONLY, 0, 1 << 20).get(1000) != 0) throw new Error("map"); } System.gc(); Files.deleteIfExists(p); System.out.println("ok: files");
    Process q = new ProcessBuilder("cmd", "/c", "echo hi").start(); if (!new String(q.getInputStream().readAllBytes()).contains("hi")) throw new Error("process"); System.out.println("ok: processes");
    var g = new java.awt.image.BufferedImage(200, 50, 1); var d = g.createGraphics(); d.setFont(new java.awt.Font("Arial", 0, 30)); d.drawString("Hydra", 5, 40); if (IntStream.range(0, 10000).filter(i -> g.getRGB(i % 200, i / 200) != 0xff000000).count() < 200) throw new Error("text"); System.out.println("ok: Java 2D text");
    System.out.println("result: PASSED, " + (System.nanoTime() - t) / 1000000 + " ms"); System.exit(0);
  }
}
