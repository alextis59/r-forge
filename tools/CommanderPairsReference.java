package forge.ai;

/** Execute the pinned parameterized method for the entries selected by its own provider. */
public final class CommanderPairsReference {
    public static void main(String[] args) {
        var test = new FlatMonteCarloCommanderPairTest();
        test.initializeModel();
        var rows = test.pairs();
        for (Object[] row : rows) {
            String pair = (String) row[0];
            test.thePairIsPutTogetherWhenBothCardsAreInHand(pair);
            System.out.printf("PAIR %s%n", pair);
        }
        System.out.printf("Completed %d original Commander pair invocations.%n", rows.length);
    }
}
