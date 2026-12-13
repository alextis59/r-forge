package forge.ai.simulation;

import forge.ai.StormGoldfishTest;

public final class StormGoldfishReference extends SimulationTest {
    public static void main(String[] args) {
        try {
            new StormGoldfishReference().initializeModel();
            new StormGoldfishTest().goldfish();
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
