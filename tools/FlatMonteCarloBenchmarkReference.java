package forge.ai;

public final class FlatMonteCarloBenchmarkReference {
    public static void main(String[] args) throws Exception {
        FlatMonteCarloBenchmark test = new FlatMonteCarloBenchmark();
        test.initializeModel();
        test.benchmark();
    }
}
