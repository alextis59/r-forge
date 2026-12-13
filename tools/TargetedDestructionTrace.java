package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameActionUtil;
import forge.game.card.Card;
import forge.game.ability.ApiType;
import forge.game.cost.CostExile;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;

public final class TargetedDestructionTrace extends SimulationTest {
    private Game fixture(String land, int count) {
        Game game = initAndCreateGame();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        one.setTeam(0);
        two.setTeam(1);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, one);
        addCards(land, count, one);
        addCardToZone("Island", one, ZoneType.Library);
        addCardToZone("Island", two, ZoneType.Library);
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

    private SpellAbility hand(Player player, String name) {
        SpellAbility ability = addCardToZone(name, player, ZoneType.Hand).getFirstSpellAbility();
        ability.setActivatingPlayer(player);
        return ability;
    }

    private static void announce(SpellAbility spell, Card... targets) {
        Player player = spell.getActivatingPlayer();
        finish(player.getGame());
        if (!((PlayerControllerAi) player.getController()).playWithRollback(spell, cast -> {
            cast.resetTargets();
            for (Card target : targets) cast.getTargets().add(target);
        })) throw new AssertionError("Could not cast " + spell);
        finish(player.getGame());
    }

    private void printed(int count) {
        Game game = fixture("Forest", 4);
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card ring = addCard("Sol Ring", two);
        Card anthem = addCard("Glorious Anthem", two);
        Card[] targets = java.util.Arrays.copyOf(new Card[] { ring, anthem }, count);
        announce(hand(one, "Force of Vigor"), targets);
        drain(game);
        long tapped = one.getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> card.isLand() && card.isTapped()).count();
        System.out.printf("TRACE targeted-destruction|vigor-%d|%d|%b|%b%n",
                count, tapped, inPlay(two, "Sol Ring"), inPlay(two, "Glorious Anthem"));
    }

    private static boolean inPlay(Player player, String name) {
        return player.getCardsIn(ZoneType.Battlefield).stream().anyMatch(card -> card.getName().equals(name));
    }

    private void pitch() {
        Game game = fixture("Forest", 0);
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card ring = addCard("Sol Ring", one);
        Card anthem = addCard("Glorious Anthem", one);
        SpellAbility printed = hand(two, "Force of Vigor");
        addCardToZone("Soul Warden", two, ZoneType.Hand);
        addCardToZone("Grizzly Bears", two, ZoneType.Hand);
        finish(game);
        SpellAbility alternate = GameActionUtil.getAlternativeCosts(printed, two, false).stream()
                .filter(sa -> sa.getPayCosts().getCostParts().stream().anyMatch(
                        cost -> cost instanceof CostExile exile && exile.getFrom().contains(ZoneType.Hand)))
                .findFirst().orElseThrow();
        announce(alternate, ring, anthem);
        drain(game);
        System.out.printf("TRACE targeted-destruction|vigor-pitch|%s|%d|%d%n",
                two.getCardsIn(ZoneType.Exile).getFirst().getName(), two.getLife(),
                one.getCardsIn(ZoneType.Graveyard).size());
    }

    private void spite(int removed) {
        Game game = fixture("Swamp", 3);
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card[] targets = { addCard("Grizzly Bears", two), addCard("Hill Giant", two) };
        announce(hand(one, "Reckless Spite"), targets);
        for (int i = 0; i < removed; ++i) game.getAction().exile(targets[i], null, null);
        finish(game);
        drain(game);
        System.out.printf("TRACE targeted-destruction|spite-%d|%d|%d%n",
                removed, one.getLife(), two.getCardsIn(ZoneType.Graveyard).size());
    }

    private void retriever() {
        Game game = fixture("Forest", 4);
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card retriever = addCard("Myr Retriever", two);
        Card ornithopter = addCard("Ornithopter", two);
        announce(hand(one, "Force of Vigor"), retriever, ornithopter);
        drain(game);
        System.out.printf("TRACE targeted-destruction|retriever|%s|%s%n",
                two.getCardsIn(ZoneType.Graveyard).getFirst().getName(),
                two.getCardsIn(ZoneType.Hand).getFirst().getName());
    }

    private void regeneration() {
        Game game = fixture("Swamp", 3);
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        addCard("Forest", two);
        Card boa = addCard("River Boa", two);
        Card giant = addCard("Hill Giant", two);
        announce(hand(one, "Reckless Spite"), boa, giant);
        SpellAbility regenerate = boa.getSpellAbilities().stream()
                .filter(sa -> sa.getApi() == ApiType.Regenerate).findFirst().orElseThrow();
        regenerate.setActivatingPlayer(two);
        announce(regenerate);
        drain(game);
        System.out.printf("TRACE targeted-destruction|regeneration|%b|%b|%b|%d%n",
                inPlay(two, "River Boa"), boa.isTapped(), inPlay(two, "Hill Giant"), one.getLife());
    }

    public static void main(String[] args) {
        try {
            TargetedDestructionTrace trace = new TargetedDestructionTrace();
            trace.initializeModel();
            for (int i = 0; i <= 2; i++) trace.printed(i);
            trace.pitch();
            for (int i = 0; i <= 2; i++) trace.spite(i);
            trace.retriever();
            trace.regeneration();
            System.exit(0);
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
    }
}
