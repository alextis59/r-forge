package forge.ai.simulation;

import forge.ai.AiPlayDecision;
import forge.ai.PlayerControllerAi;
import forge.ai.SpecialCardAi;
import forge.game.Game;
import forge.game.GameEntity;
import forge.game.ability.AbilityKey;
import forge.game.card.Card;
import forge.game.card.CardCollection;
import forge.game.combat.Combat;
import forge.game.combat.CombatUtil;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;
import org.apache.commons.lang3.tuple.ImmutablePair;

public final class ChannelerPriceTrace extends SimulationTest {
    private Game fixture() {
        Game game = initAndCreateGame();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        one.setTeam(0);
        two.setTeam(1);
        one.setLife(20, null);
        two.setLife(20, null);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, one, 1);
        return game;
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) { }
    }

    private static void resolveTop(Game game) {
        game.getStack().resolveStack();
        finish(game);
    }

    private static void resolve(Game game) {
        while (!game.getStack().isEmpty()) resolveTop(game);
    }

    private SpellAbility cast(Player player, String name, Object target) {
        Card host = addCardToZone(name, player, ZoneType.Hand);
        SpellAbility ability = host.getFirstSpellAbility();
        ability.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability, cast -> {
            if (target instanceof SpellAbility spell) {
                cast.resetTargets();
                cast.getTargets().add(spell);
            } else if (target instanceof GameEntity entity) {
                cast.resetTargets();
                cast.getTargets().add(entity);
            }
        })) throw new AssertionError("Could not cast " + name);
        finish(player.getGame());
        return ability;
    }

    private Card channeler(Player player) {
        Card host = addCard("Dragon's Rage Channeler", player);
        host.setSickness(false);
        addCards("Mountain", 2, player);
        for (String name : List.of("Forest", "Shock", "Grizzly Bears")) {
            addCardToZone(name, player, ZoneType.Graveyard);
        }
        Card top = addCardToZone("Ornithopter", player, ZoneType.Library);
        player.getGame().getAction().moveToLibrary(top, 0, null);
        finish(player.getGame());
        return host;
    }

    private static void chooseSurveil(Player player, boolean mill) {
        Game game = player.getGame();
        player.runWithController(() -> resolveTop(game), new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public ImmutablePair<CardCollection, CardCollection> arrangeForSurveil(CardCollection top) {
                return mill ? ImmutablePair.of(new CardCollection(), top)
                            : ImmutablePair.of(top, new CardCollection());
            }
        });
    }

    private void delirium() {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card host = channeler(one);
        addCards("Island", 2, two);
        SpellAbility bolt = cast(one, "Lightning Bolt", two);
        if (game.getStack().size() != 2) throw new AssertionError("Expected spell and trigger");
        cast(two, "Counterspell", bolt);
        resolveTop(game);
        chooseSurveil(one, true);
        System.out.printf("TRACE channeler-price|surveil-after-counter|%d|%d|%b|%d|%d%n",
                host.getNetPower(), host.getNetToughness(), host.hasKeyword(Keyword.FLYING),
                two.getLife(), one.getSurveilThisTurn());
        game.getPhaseHandler().devModeSet(PhaseType.COMBAT_DECLARE_ATTACKERS, one, false);
        Combat combat = new Combat(one);
        game.getPhaseHandler().setCombat(combat);
        if (CombatUtil.validateAttackers(combat)) throw new AssertionError("Delirious Channeler may not stay back");
        Card artifact = one.getCardsIn(ZoneType.Graveyard).stream()
                .filter(c -> c.getName().equals("Ornithopter")).findFirst().orElseThrow();
        game.getAction().exile(artifact, null, AbilityKey.newMap());
        finish(game);
        combat = new Combat(one);
        game.getPhaseHandler().setCombat(combat);
        if (!CombatUtil.validateAttackers(combat)) throw new AssertionError("Channeler must be allowed to stay back");
        System.out.printf("TRACE channeler-price|delirium-lost|%d|%d|%b%n",
                host.getNetPower(), host.getNetToughness(), host.hasKeyword(Keyword.FLYING));
    }

    private void triggeredSurveil(boolean stifle) {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card host = channeler(one);
        addCard("Island", two);
        cast(one, "Lightning Bolt", two);
        if (stifle) {
            cast(two, "Stifle", game.getStack().peekAbility());
        } else {
            game.getAction().moveToHand(host, null);
            chooseSurveil(one, false);
        }
        resolve(game);
        System.out.printf("TRACE channeler-price|surveil-%b|%d|%d%n",
                stifle, two.getLife(), one.getSurveilThisTurn());
    }

    private void bloodMoon() {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        for (String name : List.of("Blood Moon", "Taiga", "Mountain")) addCard(name, one);
        Card tomb = addCard("Ancient Tomb", two);
        for (String name : List.of("Wasteland", "Island", "Snow-Covered Forest")) addCard(name, two);
        finish(game);
        cast(one, "Price of Progress", null);
        game.getAction().moveToHand(tomb, null);
        resolve(game);
        System.out.printf("TRACE channeler-price|blood-moon|%d|%d%n", one.getLife(), two.getLife());
    }

    private void simultaneous() {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        for (String name : List.of("Taiga", "Mountain", "Forest")) addCard(name, one);
        addCard("Tropical Island", two);
        one.setLife(2, null);
        two.setLife(2, null);
        cast(one, "Price of Progress", null);
        resolve(game);
        if (!game.getOutcome().isDraw()) throw new AssertionError("Expected a simultaneous draw");
        System.out.printf("TRACE channeler-price|simultaneous-draw|%d|%d%n", one.getLife(), two.getLife());
    }

    private void prevention() {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        for (String name : List.of("Ancient Tomb", "Mountain", "Forest")) addCard(name, one);
        for (String name : List.of("Tropical Island", "High Market", "Wasteland", "Plains")) addCard(name, two);
        cast(one, "Price of Progress", null);
        cast(two, "Mending Hands", two);
        resolve(game);
        System.out.printf("TRACE channeler-price|prevention|%d|%d%n", one.getLife(), two.getLife());
    }

    private void counted(String spell, List<String> board, List<String> defending) {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        for (String name : board) addCard(name, one);
        for (String name : defending) addCard(name, two);
        cast(one, spell, null);
        resolve(game);
        System.out.printf("TRACE channeler-price|%s|%d|%d%n", spell, one.getLife(), two.getLife());
    }

    private void lynxLeaves(boolean leaves) {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        for (String name : List.of("Mountain", "Mountain", "Mountain", "Taiga")) addCard(name, one);
        for (String name : List.of("Plains", "High Market", "Tropical Island")) addCard(name, two);
        cast(one, "Sunspine Lynx", null);
        resolveTop(game);
        if (game.getStack().size() != 1) throw new AssertionError("Expected the Lynx's trigger");
        if (leaves) {
            Card host = one.getCreaturesInPlay().stream()
                    .filter(card -> card.getName().equals("Sunspine Lynx")).findFirst().orElseThrow();
            game.getAction().moveToHand(host, null);
            finish(game);
        }
        cast(two, "Mending Hands", two);
        resolve(game);
        System.out.printf("%s channeler-price|lynx-leaves-%b|%d|%d%n",
                leaves ? "DIVERGENCE" : "TRACE", leaves, one.getLife(), two.getLife());
    }

    private void strategy(int turn, String otherLand) {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, one, turn);
        one.setLife(15, null);
        for (String name : List.of("Taiga", "Mountain", "Forest", "Wasteland")) addCard(name, one);
        for (String name : List.of("Ancient Tomb", "Tropical Island", otherLand)) addCard(name, two);
        SpellAbility spell = addCardToZone("Price of Progress", one, ZoneType.Hand).getFirstSpellAbility();
        spell.setActivatingPlayer(one);
        finish(game);
        boolean plays = SpecialCardAi.PriceOfProgress.consider(one, spell).decision() == AiPlayDecision.WillPlay;
        System.out.printf("TRACE channeler-price|ai-%d-%s|%b%n", turn, otherLand, plays);
    }

    public static void main(String[] args) {
        try {
            ChannelerPriceTrace trace = new ChannelerPriceTrace();
            trace.initializeModel();
            trace.delirium();
            trace.triggeredSurveil(false);
            trace.triggeredSurveil(true);
            trace.bloodMoon();
            trace.simultaneous();
            trace.prevention();
            trace.counted("Acidic Soil", List.of("Mountain", "Mountain", "Taiga"), List.of("Island", "High Market"));
            trace.counted("Wing Storm", List.of("Forest", "Forest", "Forest", "Air Elemental"), List.of("Air Elemental", "Air Elemental"));
            trace.counted("Sunspine Lynx", List.of("Mountain", "Mountain", "Mountain", "Taiga"), List.of("Island", "High Market", "Tropical Island"));
            trace.counted("Typhoon", List.of("Forest", "Island", "Island"), List.of("Island", "High Market", "Tropical Island"));
            trace.lynxLeaves(false);
            trace.lynxLeaves(true);
            trace.strategy(9, "High Market");
            trace.strategy(10, "Island");
            trace.strategy(10, "High Market");
            System.exit(0);
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
    }
}
