package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameEntity;
import forge.game.ability.AbilityKey;
import forge.game.card.Card;
import forge.game.card.CardCopyService;
import forge.game.phase.PhaseType;
import forge.game.player.DelayedReveal;
import forge.game.player.Player;
import forge.game.player.PlayerActionConfirmMode;
import forge.game.spellability.SpellAbility;
import forge.game.trigger.WrappedAbility;
import forge.game.zone.ZoneType;
import forge.util.collect.FCollectionView;
import java.util.List;
import java.util.Map;
import java.util.function.Consumer;
import java.util.stream.Collectors;

public final class ReboundTrace extends SimulationTest {
    private static Player player(Game game) { return game.getPlayers().get(1); }
    private static Player opponent(Game game) { return game.getPlayers().get(0); }

    private Game fixture() {
        Game game = initAndCreateGame();
        Player p = player(game), q = opponent(game);
        p.setTeam(1);
        q.setTeam(0);
        for (Player participant : List.of(p, q)) {
            participant.setLife(20, null);
            addCards("Island", 3, participant);
            addCard("Plains", participant);
            addCard("Mountain", participant);
            for (int i = 0; i < 5; i++) addCardToZone("Forest", participant, ZoneType.Library);
        }
        addCard("Grizzly Bears", p);
        addCard("Wall of Omens", p);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, p, 1);
        finish(game);
        return game;
    }

    private void chooseRebound(Player player, boolean accept, GameEntity target) {
        Game game = player.getGame();
        player.dangerouslySetController(new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public boolean confirmTrigger(WrappedAbility wrapper) {
                return accept;
            }

            @Override
            public <T extends GameEntity> T chooseSingleEntityForEffect(FCollectionView<T> options,
                    DelayedReveal reveal, SpellAbility ability, String title, boolean optional,
                    Player targetedPlayer, Map<String, Object> params) {
                if (ability.hasParam("WithoutManaCost") && options.size() == 1) {
                    return accept ? options.get(0) : null;
                }
                return super.chooseSingleEntityForEffect(options, reveal, ability, title, optional, targetedPlayer, params);
            }

            @Override
            public boolean confirmAction(SpellAbility ability, PlayerActionConfirmMode mode,
                    String message, List<String> options, Card shown, Map<String, Object> params) {
                if (ability.hasParam("WithoutManaCost")) return accept;
                return super.confirmAction(ability, mode, message, options, shown, params);
            }

            @Override
            public boolean playSaFromPlayEffect(SpellAbility spell) {
                spell.setActivatingPlayer(player);
                if (!accept || target == null || !spell.canPlay() || !spell.canTarget(target)) return false;
                Card host = spell.getHostCard();
                Card proposed = CardCopyService.getLKICopy(host);
                proposed.setLKICMC(-1);
                proposed.setLastKnownZone(game.getStackZone());
                proposed.setCastFrom(host.getZone());
                if (!spell.checkRestrictions(proposed, player)) return false;
                if (!spell.getPayCosts().getTotalMana().isZero()) {
                    throw new AssertionError("Rebound offered a paid cast");
                }
                return playWithRollback(spell, sa -> sa.getTargets().add(target));
            }
        });
    }

    private static Card find(Player p, String name) {
        return p.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.getName().equals(name)).findFirst().orElseThrow();
    }

    private static String cards(Player p, ZoneType zone) {
        return p.getCardsIn(zone).stream().map(Card::getName).sorted().collect(Collectors.joining(","));
    }

    private static void trace(Game game, String scenario, String step) {
        Player p = player(game);
        int bears = (int) p.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.getName().equals("Grizzly Bears")).count();
        long forests = p.getCardsIn(ZoneType.Hand).stream().filter(c -> c.getName().equals("Forest")).count();
        boolean bearTapped = p.getCardsIn(ZoneType.Battlefield).stream()
                .anyMatch(c -> c.getName().equals("Grizzly Bears") && c.isTapped());
        boolean wallTapped = find(p, "Wall of Omens").isTapped();
        System.out.printf("TRACE rebound|%s|%s|%d|%d|%s|%s|%d|%d|%b|%b%n", scenario, step,
                game.getStack().size(), opponent(game).getLife(), cards(p, ZoneType.Exile),
                cards(p, ZoneType.Graveyard), bears, forests, bearTapped, wallTapped);
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Targets can create ward triggers during announcement.
        }
    }

    private static void resolveOne(Game game) {
        game.getStack().resolveStack();
        finish(game);
    }

    private static void resolve(Game game) {
        while (!game.getStack().isEmpty()) resolveOne(game);
    }

    private static void upkeep(Game game, Player who) {
        var phase = game.getPhaseHandler();
        // Advance from late in the current turn without introducing a draw in these checkpoints.
        phase.devModeSet(PhaseType.END_OF_TURN, phase.getPlayerTurn(), phase.getTurn());
        if (!phase.devAdvanceThroughTurnEnd(PhaseType.UPKEEP, () -> resolve(game))
                || phase.getPlayerTurn() != who) throw new AssertionError("Wrong upkeep");
        finish(game);
    }

    private Card cast(Player p, String name, Consumer<SpellAbility> choice) {
        Card card = addCardToZone(name, p, ZoneType.Hand);
        var spell = card.getFirstSpellAbility();
        spell.setActivatingPlayer(p);
        if (!((PlayerControllerAi) p.getController()).playWithRollback(spell, choice)) {
            throw new AssertionError("Could not cast " + name);
        }
        return card;
    }

    private Card initialBlink(Game game) {
        Player p = player(game);
        return cast(p, "Ephemerate", sa -> sa.getTargets().add(find(p, "Grizzly Bears")));
    }

    private void retarget() {
        Game game = fixture();
        Player p = player(game), q = opponent(game);
        Card bear = find(p, "Grizzly Bears");
        long bearVisit = bear.getGameTimestamp();
        Card first = initialBlink(game);
        resolveOne(game);
        if (find(p, "Grizzly Bears").getGameTimestamp() == bearVisit
                || p.getCardsIn(ZoneType.Exile).get(0).getId() != first.getId()) {
            throw new AssertionError("First cast did not blink and exile");
        }
        trace(game, "retarget", "first-resolution");
        upkeep(game, q);
        trace(game, "retarget", "other-upkeep");
        Card wall = find(p, "Wall of Omens");
        long wallVisit = wall.getGameTimestamp();
        chooseRebound(p, true, wall);
        upkeep(game, p);
        trace(game, "retarget", "next-upkeep");
        resolveOne(game);
        trace(game, "retarget", "cast-from-exile");
        resolve(game);
        if (find(p, "Wall of Omens").getGameTimestamp() == wallVisit
                || p.getCardsIn(ZoneType.Graveyard).get(0).getId() != first.getId()) {
            throw new AssertionError("Second cast did not blink the new target");
        }
        trace(game, "retarget", "second-resolution");
        upkeep(game, q);
        upkeep(game, p);
        trace(game, "retarget", "following-upkeep");
    }

    private void spentTriggers() {
        for (String scenario : List.of("declined", "stifled", "restricted")) {
            Game game = fixture();
            Player p = player(game), q = opponent(game);
            initialBlink(game);
            resolve(game);
            upkeep(game, q);
            if (scenario.equals("restricted")) addCard("Drannith Magistrate", q);
            chooseRebound(p, !scenario.equals("declined"), find(p, "Wall of Omens"));
            upkeep(game, p);
            if (scenario.equals("stifled")) {
                var trigger = game.getStack().peekAbility();
                cast(q, "Stifle", sa -> sa.getTargets().add(trigger));
            }
            resolve(game);
            trace(game, scenario, "first-upkeep");
            upkeep(game, q);
            upkeep(game, p);
            trace(game, scenario, "following-upkeep");
        }
    }

    private void failedSpells() {
        for (String scenario : List.of("countered", "illegal-target")) {
            Game game = fixture();
            Player p = player(game), q = opponent(game);
            initialBlink(game);
            if (scenario.equals("countered")) {
                var spell = game.getStack().peekAbility();
                cast(q, "Counterspell", sa -> sa.getTargets().add(spell));
            } else {
                game.getAction().moveToGraveyard(find(p, "Grizzly Bears"), null, AbilityKey.newMap());
            }
            resolve(game);
            trace(game, scenario, "initial-spell");
            upkeep(game, q);
            upkeep(game, p);
            trace(game, scenario, "next-upkeep");
        }
    }

    private void staggershock() {
        Game game = fixture();
        Player p = player(game), q = opponent(game);
        cast(p, "Staggershock", sa -> sa.getTargets().add(q));
        resolve(game);
        trace(game, "staggershock", "first-resolution");
        upkeep(game, q);
        chooseRebound(p, true, q);
        upkeep(game, p);
        resolve(game);
        trace(game, "staggershock", "second-resolution");
    }

    private void breath() {
        Game game = fixture();
        Player p = player(game), q = opponent(game);
        cast(p, "Ojutai's Breath", sa -> sa.getTargets().add(find(p, "Grizzly Bears")));
        resolve(game);
        upkeep(game, q);
        chooseRebound(p, true, find(p, "Wall of Omens"));
        upkeep(game, p);
        trace(game, "breath", "first-frozen");
        resolve(game);
        upkeep(game, q);
        upkeep(game, p);
        trace(game, "breath", "second-frozen");
        upkeep(game, q);
        upkeep(game, p);
        trace(game, "breath", "thawed");
    }

    public static void main(String[] args) {
        try {
            var trace = new ReboundTrace();
            trace.initializeModel();
            trace.retarget();
            trace.spentTriggers();
            trace.failedSpells();
            trace.staggershock();
            trace.breath();
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
        System.exit(0);
    }
}
