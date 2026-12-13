package forge.ai.simulation;

import forge.ai.ComputerUtil;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameActionUtil;
import forge.game.card.Card;
import forge.game.card.CardCollection;
import forge.game.card.CardCollectionView;
import forge.game.cost.CostExile;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;

public final class DelveTrace extends SimulationTest {
    private static final String CRUISE = "Treasure Cruise";
    private static final List<String> FODDER = List.of(
        "Grizzly Bears", "Mountain", "Shock", "Forest", "Swamp", "Plains", "Opt", "Island");

    private Game fixture(int islands, int graveyard) {
        Game game = initAndCreateGame();
        Player player = game.getPlayers().getFirst();
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player);
        addCards("Island", islands, player);
        for (int i = 0; i < 9; i++) addCardToZone("Forest", player, ZoneType.Library);
        for (String card : FODDER.subList(0, graveyard)) addCardToZone(card, player, ZoneType.Graveyard);
        return game;
    }

    private static void cast(Player player, SpellAbility ability) {
        cast(player, ability, 0);
    }

    private static void cast(Player player, SpellAbility ability, int x) {
        ability.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability, cast -> {
            if (cast.costHasManaX()) cast.setXManaCostPaid(x);
        })) {
            throw new AssertionError("Unable to play " + ability);
        }
        Game game = player.getGame();
        game.getAction().checkStateEffects(true);
        game.getStack().resolveStack();
        game.getAction().checkStateEffects(true);
    }

    private static void report(String name, Player player) {
        report("TRACE", name, player);
    }

    private static void report(String kind, String name, Player player) {
        long tapped = player.getCardsIn(ZoneType.Battlefield).stream()
            .filter(card -> card.isLand() && card.isTapped()).count();
        System.out.printf("%s delve|%s|%d|%d|%d|%d%n", kind, name, tapped,
            player.getCardsIn(ZoneType.Graveyard).size(), player.getCardsIn(ZoneType.Exile).size(),
            player.getCardsIn(ZoneType.Hand).size());
    }

    private void cruise(String name, int lands, int grave, String modifier, boolean ownModifier) {
        Game game = fixture(lands, grave);
        Player player = game.getPlayers().getFirst();
        if (modifier != null) addCard(modifier, ownModifier ? player : game.getPlayers().get(1));
        Card spell = addCardToZone(CRUISE, player, ZoneType.Hand);
        cast(player, spell.getFirstSpellAbility());
        if (name.equals("full") && player.getCardsIn(ZoneType.Graveyard).stream()
                .noneMatch(card -> card.getName().equals("Grizzly Bears"))) {
            throw new AssertionError("Expected the creature to remain in the graveyard");
        }
        report(name, player);
    }

    private void select(String name, int count) {
        Game game = fixture(8 - count, 8);
        Player player = game.getPlayers().getFirst();
        Card spell = addCardToZone(CRUISE, player, ZoneType.Hand);
        PlayerControllerAi selector = new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public CardCollectionView chooseCardsToDelve(int generic, CardCollection grave) {
                return new CardCollection(grave.subList(0, count));
            }
        };
        player.runWithController(() -> cast(player, spell.getFirstSpellAbility()), selector);
        report(name, player);
    }

    private void escape(boolean disjoint) {
        Game game = fixture(1, 8);
        Player player = game.getPlayers().getFirst();
        addCardToZone("Forest", player, ZoneType.Graveyard);
        addCardToZone("Forest", player, ZoneType.Graveyard);
        Card spell = addCardToZone(CRUISE, player, ZoneType.Graveyard);
        addCard("Underworld Breach", player);
        game.getAction().checkStateEffects(true);
        SpellAbility escaped = GameActionUtil.getAlternativeCosts(spell.getFirstSpellAbility(), player, false)
            .stream().filter(SpellAbility::isEscape).findFirst().orElseThrow();
        if (disjoint) {
            CostExile escapeCost = escaped.getPayCosts().getCostParts().stream()
                .filter(CostExile.class::isInstance).map(CostExile.class::cast).findFirst().orElseThrow();
            CardCollection reserved = ComputerUtil.chooseExileFrom(player, escapeCost, spell, 3, escaped, false);
            if (reserved == null || reserved.size() != 3 || reserved.contains(spell)) {
                throw new AssertionError("Expected three other cards reserved for escape");
            }
            PlayerControllerAi selector = new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
                @Override
                public CardCollectionView chooseCardsToDelve(int generic, CardCollection grave) {
                    grave.removeAll(reserved);
                    return super.chooseCardsToDelve(generic, grave);
                }
            };
            player.runWithController(() -> cast(player, escaped), selector);
            report("escape", player);
        } else {
            cast(player, escaped);
            report("DIVERGENCE", "automatic-escape", player);
        }
    }

    private void dig() {
        Game game = fixture(2, 8);
        Player player = game.getPlayers().getFirst();
        Card spell = addCardToZone("Dig Through Time", player, ZoneType.Hand);
        cast(player, spell.getFirstSpellAbility());
        report("dig", player);
    }

    private void variable() {
        Game game = fixture(0, 5);
        Player player = game.getPlayers().getFirst();
        addCards("Swamp", 4, player);
        Card spell = addCardToZone("Empty the Pits", player, ZoneType.Hand);
        cast(player, spell.getFirstSpellAbility(), 2);
        if (player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> card.isToken() && card.isTapped()).count() != 2) {
            throw new AssertionError("Expected two tapped Zombie tokens");
        }
        report("variable", player);
    }

    public static void main(String[] args) {
        try {
            DelveTrace trace = new DelveTrace();
            trace.initializeModel();
            trace.cruise("ordinary", 8, 0, null, false);
            trace.cruise("partial", 4, 4, null, false);
            trace.cruise("full", 1, 8, null, false);
            trace.cruise("raised", 1, 8, "Sphere of Resistance", false);
            trace.cruise("reduced", 1, 8, "Goblin Electromancer", true);
            trace.select("selected", 2);
            trace.select("declined", 0);
            trace.escape(false);
            trace.escape(true);
            trace.dig();
            trace.variable();
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
