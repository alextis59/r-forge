package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameEntity;
import forge.game.GameEntityCounterTable;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CardDamageTable;
import forge.game.card.CounterEnumType;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.Map;

public final class FrogFlowTrace extends SimulationTest {
    private Game fixture() {
        Game game = initAndCreateGame();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        one.setTeam(0);
        two.setTeam(1);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, one, 1);
        for (Player player : game.getPlayers()) {
            for (int i = 0; i < 4; i++) addCardToZone("Island", player, ZoneType.Library);
        }
        return game;
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) { }
    }

    private static void resolve(Game game) {
        finish(game);
        while (!game.getStack().isEmpty()) {
            game.getStack().resolveStack();
            finish(game);
        }
    }

    private static void play(Player player, SpellAbility ability) {
        ability.setActivatingPlayer(player);
        finish(player.getGame());
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability, cast -> { })) {
            throw new AssertionError("Could not play " + ability);
        }
        resolve(player.getGame());
    }

    private static SpellAbility activated(Card card, ApiType api) {
        return card.getSpellAbilities().stream().filter(a -> a.getApi() == api).findFirst().orElseThrow();
    }

    private void hit(String mode) {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card frog = addCard("Psychic Frog", one);
        frog.setSickness(false);
        addCardToZone("Swamp", one, ZoneType.Hand);
        GameEntity target = switch (mode) {
            case "player" -> two;
            case "walker" -> addCard("Jace Beleren", two);
            default -> addCard("Hill Giant", two);
        };
        if (mode.equals("walker")) {
            ((Card) target).addCounterInternal(CounterEnumType.LOYALTY, 3, two, false, null, null);
        }
        play(one, activated(frog, ApiType.PutCounter));
        if (frog.getNetPower() != 2 || frog.getNetToughness() != 3) {
            throw new AssertionError("Frog did not gain a +1/+1 counter");
        }
        CardDamageTable hits = new CardDamageTable();
        hits.put(frog, target, 2);
        if (mode.equals("blocked")) hits.put((Card) target, frog, 3);
        game.getAction().dealDamage(true, hits, new CardDamageTable(), new GameEntityCounterTable(), null);
        finish(game);
        if (mode.equals("walker")) {
            if (((Card) target).getCounters(CounterEnumType.LOYALTY) != 1) {
                throw new AssertionError("Jace did not receive two damage");
            }
            game.getAction().exile(frog, null, Map.of());
        }
        resolve(game);
        System.out.printf("TRACE frog-flow|frog-%s|%d|%d%n", mode, one.getCardsIn(ZoneType.Hand).size(), two.getLife());
    }

    private void flight() {
        Game game = fixture();
        Player one = game.getPlayers().getFirst();
        Card frog = addCard("Psychic Frog", one);
        for (String card : List.of("Swamp", "Forest", "Plains")) addCardToZone(card, one, ZoneType.Graveyard);
        play(one, activated(frog, ApiType.Pump));
        System.out.printf("TRACE frog-flow|frog-flight|%d|%b%n",
                one.getCardsIn(ZoneType.Exile).size(), frog.hasKeyword(Keyword.FLYING));
    }

    private void flow(String mode, List<String> graveyard) {
        Game game = fixture();
        Player one = game.getPlayers().getFirst();
        addCard("Island", one);
        addCard("Island", one);
        for (String card : graveyard) addCardToZone(card, one, ZoneType.Graveyard);
        play(one, addCardToZone("Flow State", one, ZoneType.Hand).getFirstSpellAbility());
        System.out.printf("TRACE frog-flow|flow-%s|%d|%d%n", mode,
                one.getCardsIn(ZoneType.Hand).size(), one.getCardsIn(ZoneType.Library).size());
    }

    public static void main(String[] args) {
        try {
            FrogFlowTrace trace = new FrogFlowTrace();
            trace.initializeModel();
            for (String mode : List.of("player", "walker", "blocked")) trace.hit(mode);
            trace.flight();
            trace.flow("empty", List.of());
            trace.flow("instants", List.of("Brainstorm", "Opt"));
            trace.flow("both", List.of("Brainstorm", "Ponder"));
            System.exit(0);
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
    }
}
