package forge.ai.simulation;

/** Run the original assertion and retain the candidate values it prints for each land. */
public final class LandPlayReference {
    public static void main(String[] args) {
        try {
            SpellAbilityPickerSimulationTest test = new SpellAbilityPickerSimulationTest();
            test.initializeModel();
            test.ensureAllLandsArePlayable();
        } catch (Throwable t) {
            t.printStackTrace();
            System.exit(1);
        }
        System.exit(0);
    }
}
