package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameObject;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;

public final class ConvergeTrace extends SimulationTest {
    private Game fixture(String... lands) {
        Game game = initAndCreateGame();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        one.setTeam(0);
        two.setTeam(1);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, one);
        for (String land : lands) addCard(land, one);
        for (Player player : game.getPlayers()) {
            for (int i = 0; i < 8; i++) addCardToZone("Island", player, ZoneType.Library);
        }
        return game;
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) { }
    }

    private static void drain(Game game) {
        while (!game.getStack().isEmpty()) {
            game.getStack().resolveStack();
            finish(game);
        }
    }

    private int cast(Player player, String name, GameObject target, int x) {
        Game game = player.getGame();
        SpellAbility spell = addCardToZone(name, player, ZoneType.Hand).getFirstSpellAbility();
        spell.setActivatingPlayer(player);
        if (spell.costHasManaX()) spell.setXManaCostPaid(x);
        finish(game);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(spell, announced -> {
            if (announced.costHasManaX()) announced.setXManaCostPaid(x);
            announced.resetTargets();
            if (target != null) announced.getTargets().add(target);
        })) throw new AssertionError("Could not cast " + spell);
        int colors = game.getStack().peekAbility().getPayingColors().countColors();
        finish(game);
        return colors;
    }

    private void ending(String name, String targetName, int x, String... lands) {
        Game game = fixture(lands);
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card target = addCard(targetName, two);
        int colors = cast(one, "Prismatic Ending", target, x);
        drain(game);
        boolean exiled = two.getCardsIn(ZoneType.Exile).stream().anyMatch(card -> card.getName().equals(targetName));
        System.out.printf("TRACE converge|ending-%s|%d|%b%n", name, colors, exiled);
    }

    private void draws() {
        Game painful = fixture("Swamp", "Forest", "Island", "Swamp");
        Player one = painful.getPlayers().getFirst();
        int colors = cast(one, "Painful Truths", null, 0);
        drain(painful);
        System.out.printf("TRACE converge|painful|%d|%d|%d%n",
                colors, one.getCardsIn(ZoneType.Hand).size(), one.getLife());

        Game brilliant = fixture("Island", "Forest", "Swamp", "Mountain");
        one = brilliant.getPlayers().getFirst();
        colors = cast(one, "Brilliant Spectrum", null, 0);
        drain(brilliant);
        System.out.printf("TRACE converge|brilliant|%d|%d|%d%n",
                colors, one.getCardsIn(ZoneType.Hand).size(), one.getCardsIn(ZoneType.Graveyard).size());
    }

    private void omens() {
        Game game = fixture("Island", "Forest", "Swamp", "Swamp", "Mountain");
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        for (int i = 0; i < 5; i++) addCardToZone("Island", two, ZoneType.Hand);
        int colors = cast(one, "Arcane Omens", two, 0);
        drain(game);
        System.out.printf("TRACE converge|omens|%d|%d%n", colors, two.getCardsIn(ZoneType.Hand).size());
    }

    private void flames() {
        Game game = fixture("Mountain", "Island", "Forest");
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        addCard("Serra Angel", one);
        addCard("Hill Giant", two);
        addCard("Grizzly Bears", two);
        int colors = cast(one, "Radiant Flames", null, 0);
        drain(game);
        System.out.printf("TRACE converge|flames|%d|%d|%d%n",
                colors, two.getCardsIn(ZoneType.Graveyard).size(), two.getLife());
    }

    private void sweep() {
        Game game = fixture("Island", "Island", "Island", "Forest");
        Player one = game.getPlayers().getFirst();
        int colors = cast(one, "Sweep the Skies", null, 2);
        drain(game);
        long tokens = one.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isToken).count();
        System.out.printf("TRACE converge|sweep|%d|%d%n", colors, tokens);
    }

    private void exert(boolean grows) {
        Game game = fixture("Island", "Island", "Island", "Forest", "Mountain");
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        addCard("Forest", two);
        Card giant = addCard("Hill Giant", two);
        int colors = cast(one, "Exert Influence", giant, 0);
        if (grows) cast(two, "Giant Growth", giant, 0);
        drain(game);
        boolean stolen = one.getCardsIn(ZoneType.Battlefield).stream()
                .anyMatch(card -> card.getName().equals("Hill Giant"));
        System.out.printf("TRACE converge|exert-%b|%d|%b%n", grows, colors, stolen);
    }

    private void counters(String name, int x, String... lands) {
        Game game = fixture(lands);
        Player one = game.getPlayers().getFirst();
        int colors = cast(one, name, null, x);
        drain(game);
        Card creature = one.getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> card.getName().equals(name)).findFirst().orElseThrow();
        System.out.printf("TRACE converge|etb|%s|%d|%d|%d%n",
                name, x, colors, creature.getCounters(CounterEnumType.P1P1));
    }

    public static void main(String[] args) {
        try {
            ConvergeTrace trace = new ConvergeTrace();
            trace.initializeModel();
            trace.ending("one", "Grizzly Bears", 2, "Plains", "Plains", "Wastes");
            trace.ending("two", "Grizzly Bears", 1, "Plains", "Plains", "Forest");
            trace.ending("three", "Glorious Anthem", 2, "Plains", "Island", "Mountain");
            trace.ending("zero-mv", "Memnite", 0, "Plains");
            trace.draws();
            trace.omens();
            trace.flames();
            trace.sweep();
            trace.exert(false);
            trace.exert(true);
            trace.counters("Skyrider Elf", 0, "Forest", "Island");
            trace.counters("Skyrider Elf", 1, "Forest", "Island", "Plains");
            trace.counters("Glinting Creeper", 0, "Forest", "Forest", "Swamp", "Mountain", "Island");
            System.exit(0);
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
    }
}
