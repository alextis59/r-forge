package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameEntity;
import forge.game.GameEntityCounterTable;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CardDamageTable;
import forge.game.card.CounterEnumType;
import forge.game.combat.Combat;
import forge.game.combat.CombatUtil;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.player.PlayerActionConfirmMode;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.Map;

public final class DamageChoicesTrace extends SimulationTest {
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

    private void library(Player player, List<String> topFirst) {
        for (String name : topFirst.reversed()) {
            Card card = addCardToZone(name, player, ZoneType.Library);
            player.getGame().getAction().moveToLibrary(card, 0, null);
        }
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) { }
    }

    private static void resolve(Game game) {
        while (!game.getStack().isEmpty()) {
            game.getStack().resolveStack();
            finish(game);
        }
    }

    private static void damage(Game game, boolean combat, CardDamageTable hits) {
        finish(game);
        game.getAction().dealDamage(combat, hits, new CardDamageTable(), new GameEntityCounterTable(), null);
        finish(game);
    }

    private static void announce(Player player, SpellAbility ability, GameEntity target) {
        ability.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability, cast -> {
            if (target != null) {
                cast.resetTargets();
                cast.getTargets().add(target);
            }
        })) throw new AssertionError("Could not announce " + ability);
        finish(player.getGame());
    }

    private void widow(String mode) {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card host = addCard("Black Widow, Super Spy", one);
        addCard("Forest", one);
        if (mode.equals("solemnity")) addCard("Solemnity", two);
        library(two, List.of("Island", "Swamp", "Lightning Bolt", "Mountain"));
        game.getPhaseHandler().devModeSet(PhaseType.COMBAT_DAMAGE, one, false);
        CardDamageTable hits = new CardDamageTable();
        hits.put(host, two, 2);
        damage(game, true, hits);
        if (mode.equals("departed")) game.getAction().moveToHand(host, null);
        one.runWithController(() -> resolve(game), new PlayerControllerAi(game, one, one.getLobbyPlayer()) {
            @Override
            public boolean confirmAction(SpellAbility spell, PlayerActionConfirmMode confirmMode,
                    String message, List<String> options, Card shown, Map<String, Object> params) {
                return spell.getApi() == ApiType.PutCounter
                        ? !mode.equals("cast") : super.confirmAction(spell, confirmMode, message, options, shown, params);
            }
        });
        Card bolt = two.getCardsIn(ZoneType.Exile).stream()
                .filter(card -> card.getName().equals("Lightning Bolt")).findFirst().orElseThrow();
        if (mode.equals("cast")) {
            SpellAbility granted = bolt.getAllPossibleAbilities(one, false).stream()
                    .filter(sa -> sa.isSpell() && sa.getMayPlay() != null).findFirst().orElseThrow();
            announce(one, granted, two);
            resolve(game);
            System.out.printf("TRACE damage-choices|widow-cast|%d|%d%n",
                    two.getLife(), two.getCardsIn(ZoneType.Exile).size());
        } else if (mode.equals("counter")) {
            if (!bolt.mayPlay(one).isEmpty()) throw new AssertionError("Unexpected permission after the counter");
            System.out.printf("TRACE damage-choices|widow-counter|%d|%d%n",
                    host.getCounters(CounterEnumType.P1P1), two.getCardsIn(ZoneType.Exile).size());
        } else {
            System.out.printf("TRACE damage-choices|widow-%s|%b|%d%n",
                    mode, !bolt.mayPlay(one).isEmpty(), two.getCardsIn(ZoneType.Exile).size());
        }
    }

    private void cecil(String mode, int starting, int before) {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        one.setStartingLife(starting);
        one.setLife(before, null);
        Card host = addCard("Cecil, Dark Knight", one);
        boolean dies = mode.equals("died");
        Card blocker = addCard(dies ? "Hill Giant" : "Grizzly Bears", two);
        host.setTapped(true);
        CardDamageTable hits = new CardDamageTable();
        hits.put(host, blocker, 2);
        hits.put(blocker, host, dies ? 3 : 2);
        damage(game, true, hits);
        resolve(game);
        if (dies) {
            if (host.isInPlay()) throw new AssertionError("Cecil survived lethal damage");
            System.out.printf("TRACE damage-choices|cecil-died|%d%n", one.getLife());
        } else {
            System.out.printf("TRACE damage-choices|cecil-%s|%d|%b|%b%n",
                    mode, one.getLife(), host.isTransformed(), host.isTapped());
        }
    }

    private void ignition() {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        one.setLife(16, null);
        Card host = addCard("Cecil, Dark Knight", one);
        addCard("Grizzly Bears", two);
        addCard("Hill Giant", two);
        for (int i = 0; i < 5; i++) addCard("Mountain", one);
        Card ignition = addCardToZone("Chandra's Ignition", one, ZoneType.Hand);
        announce(one, ignition.getFirstSpellAbility(), host);
        game.getStack().resolveStack();
        finish(game);
        if (game.getStack().size() != 1) throw new AssertionError("Expected one Cecil trigger");
        resolve(game);
        System.out.printf("TRACE damage-choices|cecil-ignition|%d|%b%n", one.getLife(), host.isTransformed());
    }

    private void protect() {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card cecil = addCard("Cecil, Dark Knight", one);
        Card bear = addCard("Grizzly Bears", one);
        Card giant = addCard("Hill Giant", one);
        if (!cecil.changeCardState("Transform", null, null)) throw new AssertionError("Cecil could not transform");
        cecil.setSickness(false);
        bear.setSickness(false);
        game.getPhaseHandler().devModeSet(PhaseType.COMBAT_DECLARE_ATTACKERS, one);
        Combat combat = new Combat(one);
        game.getPhaseHandler().setCombat(combat);
        combat.addAttacker(cecil, two);
        combat.addAttacker(bear, two);
        finish(game);
        CombatUtil.checkDeclaredAttacker(game, cecil, combat, true);
        CombatUtil.checkDeclaredAttacker(game, bear, combat, true);
        finish(game);
        game.getAction().moveToHand(cecil, null);
        resolve(game);
        System.out.printf("TRACE damage-choices|cecil-protect|%b|%b%n",
                bear.hasKeyword(Keyword.INDESTRUCTIBLE), giant.hasKeyword(Keyword.INDESTRUCTIBLE));
    }

    public static void main(String[] args) {
        try {
            DamageChoicesTrace trace = new DamageChoicesTrace();
            trace.initializeModel();
            for (String mode : List.of("cast", "counter", "solemnity", "departed")) trace.widow(mode);
            trace.cecil("threshold", 20, 12);
            trace.cecil("above", 20, 13);
            trace.cecil("commander", 40, 22);
            trace.cecil("died", 20, 12);
            trace.ignition();
            trace.protect();
            System.exit(0);
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
    }
}
