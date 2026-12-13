import forge.card.MagicColor;
import forge.card.mana.ManaCost;
import forge.card.mana.ManaCostParser;
import forge.game.mana.ManaCostBeingPaid;

/** Compare both successive payments including a failed payment, remaining shards, and mana value. */
class ManaTrace {
    public static void main(String[] symbols) {
        byte[] colors = {MagicColor.WHITE, MagicColor.BLUE, MagicColor.BLACK, MagicColor.RED, MagicColor.GREEN, MagicColor.COLORLESS};
        for (String a : symbols) for (String b : symbols) {
            String printed = a + " " + b;
            ManaCost cost = new ManaCost(new ManaCostParser(printed));
            for (int first = 0; first < colors.length; first++) for (int second = 0; second < colors.length; second++) {
                var unpaid = new ManaCostBeingPaid(cost);
                String start = unpaid.toString();
                boolean paid = unpaid.payManaViaConvoke(colors[first]) != null;
                String middle = unpaid.toString();
                boolean done = unpaid.payManaViaConvoke(colors[second]) != null;
                System.out.println(printed + "|" + first + second + "|" + start + "|" + paid + ":" + middle
                        + "|" + done + ":" + unpaid + "|" + unpaid.getConvertedManaCost());
            }
        }
    }
}
