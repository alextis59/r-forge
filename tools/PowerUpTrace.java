package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.staticability.StaticAbilityAlternativeCost;
import forge.game.zone.ZoneType;

import java.util.List;

final class PowerUpTrace {
    private static SpellAbility ability(Card host, Player player) {
        SpellAbility ability =
                host.getSpellAbilities().stream()
                        .filter(SpellAbility::isPowerUp)
                        .findFirst()
                        .orElseThrow();
        ability.setActivatingPlayer(player);
        return ability;
    }

    private static boolean activate(Card host, Player player, boolean free) {
        SpellAbility play = ability(host, player);
        if (free) {
            var options = StaticAbilityAlternativeCost.alternativeCosts(play, host, player);
            if (options.isEmpty()) return false;
            play = options.get(0);
        }
        return play.canPlay()
                && ComputerUtilCost.canPayCost(play, player, false)
                && ((PlayerControllerAi) player.getController()).playWithRollback(play, null);
    }

    private static void state(String mode, String step, Game game, Player p, boolean success) {
        var counters =
                p.getCreaturesInPlay().stream()
                        .filter(c -> c.getName().equals("Brave Brawler"))
                        .map(c -> Integer.toString(c.getCounters(CounterEnumType.P1P1)))
                        .sorted()
                        .toList();
        var tapped =
                p.getCardsIn(ZoneType.Battlefield).stream()
                        .filter(Card::isLand)
                        .filter(Card::isTapped)
                        .count();
        System.out.printf(
                "TRACE power-up-%s-%s|%b|%d|%d|%s%n",
                mode, step, success, game.getStack().size(), tapped, String.join(",", counters));
    }

    private static void decisions(CastingTrace trace) {
        for (String mode :
                List.of(
                        "main1",
                        "main2",
                        "own-end",
                        "enemy-end",
                        "enemy-main",
                        "blocked",
                        "wins",
                        "dies",
                        "already-wins",
                        "unblocked-below",
                        "unblocked-above",
                        "unblocked-lethal",
                        "defends",
                        "shock",
                        "destroy",
                        "recent",
                        "recent-end")) {
            Game game = trace.initAndCreateGame();
            Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
            player.setTeam(1);
            other.setTeam(0);
            trace.addCards("Plains", 5, player);
            trace.addCards("Mountain", 3, other);
            trace.addCards("Swamp", 3, other);
            Card brawler = trace.addCard("Brave Brawler", player);
            Card opponent =
                    trace.addCard(
                            switch (mode) {
                                case "wins" -> "Memnite";
                                case "dies" -> "Colossal Dreadmaw";
                                case "already-wins" -> "Ornithopter";
                                default -> "Giant Spider";
                            },
                            other);
            boolean defending = mode.startsWith("enemy") || mode.equals("defends");
            Player active = defending ? other : player;
            PhaseType phase =
                    switch (mode) {
                        case "main1", "recent", "enemy-main", "shock", "destroy" -> PhaseType.MAIN1;
                        case "main2" -> PhaseType.MAIN2;
                        case "blocked",
                                        "wins",
                                        "dies",
                                        "already-wins",
                                        "unblocked-below",
                                        "unblocked-above",
                                        "unblocked-lethal",
                                        "defends" ->
                                PhaseType.COMBAT_DECLARE_BLOCKERS;
                        default -> PhaseType.END_OF_TURN;
                    };
            game.getPhaseHandler().devModeSet(phase, active);
            brawler.setTurnInZone(
                    game.getPhaseHandler().getTurn() - (mode.startsWith("recent") ? 0 : 1));
            trace.finishSpyAction(game);
            if (mode.equals("shock") || mode.equals("destroy")) {
                Card spell =
                        trace.addCardToZone(
                                mode.equals("shock") ? "Shock" : "Murder", other, ZoneType.Hand);
                if (!trace.cast(spell, other, sa -> sa.getTargets().add(brawler)))
                    throw new AssertionError(mode);
            }
            if (phase == PhaseType.COMBAT_DECLARE_BLOCKERS) {
                var combat = new forge.game.combat.Combat(active);
                Card attacker = defending ? opponent : brawler;
                combat.addAttacker(attacker, defending ? player : other);
                if (!mode.startsWith("unblocked"))
                    combat.addBlocker(attacker, defending ? brawler : opponent);
                game.getPhaseHandler().setCombat(combat);
                combat.fireTriggersForUnblockedAttackers(game);
            }
            var ai = SpellApiToAi.Converter.get(forge.game.ability.ApiType.PutCounter);
            if (mode.equals("unblocked-lethal")) other.setLife(4, null);
            // The chosen high 24 bits match the first Rust SplitMix draw from seed 3939 or 697.
            // Brace the 0.8 probability on either side while keeping game setup randomness
            // separate.
            int sample = mode.equals("unblocked-below") ? 0xccb78456 : 0xccfc7bbd;
            var saved = forge.util.MyRandom.getRandom();
            boolean play;
            try {
                forge.util.MyRandom.setRandom(
                        new java.util.Random() {
                            @Override
                            public int nextInt() {
                                return sample;
                            }
                        });
                play =
                        ai.canPlayWithSubs(player, ability(brawler, player)).decision()
                                == AiPlayDecision.WillPlay;
            } finally {
                forge.util.MyRandom.setRandom(saved);
            }
            System.out.printf("TRACE power-up-policy-%s|%b%n", mode, play);
        }
    }

    private static void granted(CastingTrace trace) {
        Game game = trace.initAndCreateGame();
        Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
        player.setTeam(1);
        other.setTeam(0);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player);
        trace.addCards("Plains", 12, player);
        trace.addCardToZone("Brave Brawler", player, ZoneType.Graveyard);
        trace.addCardToZone("Brave Brawler", other, ZoneType.Graveyard);
        Card ooze =
                game.getAction()
                        .moveTo(
                                ZoneType.Battlefield,
                                trace.addCardToZone("Necrotic Ooze", player, ZoneType.Hand),
                                null,
                                null);
        trace.finishSpyAction(game);
        for (int i : new int[] {0, 0, 1, 1}) {
            var abilities =
                    ooze.getSpellAbilities().stream().filter(SpellAbility::isPowerUp).toList();
            var ability = abilities.get(i);
            ability.setActivatingPlayer(player);
            boolean ok =
                    ability.canPlay()
                            && ComputerUtilCost.canPayCost(ability, player, false)
                            && ((PlayerControllerAi) player.getController())
                                    .playWithRollback(ability, null);
            trace.finishStack(game);
            long tapped = player.getLandsInPlay().stream().filter(Card::isTapped).count();
            System.out.printf(
                    "TRACE power-up-ooze-%d-%b|%d|%d|%d%n",
                    i, ok, abilities.size(), tapped, ooze.getCounters(CounterEnumType.P1P1));
        }
    }

    static void run(CastingTrace trace) {
        decisions(trace);
        granted(trace);
        for (String mode :
                List.of(
                        "regular",
                        "short",
                        "recent",
                        "recent-short",
                        "generic",
                        "stifle",
                        "blink",
                        "wonder",
                        "two-wonders",
                        "hulk",
                        "stacking",
                        "spirit",
                        "spirit-paid",
                        "opponent-turn")) {
            Game g = trace.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, mode.equals("opponent-turn") ? q : p);
            boolean fresh =
                    mode.startsWith("recent") || mode.equals("generic") || mode.equals("stacking");
            int lands =
                    switch (mode) {
                        case "short" -> 4;
                        case "recent", "generic" -> 3;
                        case "recent-short", "hulk" -> 2;
                        case "stacking", "spirit", "opponent-turn" -> 0;
                        case "spirit-paid" -> 5;
                        default -> 15;
                    };
            trace.addCards(mode.equals("generic") ? "Island" : "Plains", lands, p);
            trace.addCards("Island", 2, q);
            if (mode.equals("wonder") || mode.equals("two-wonders"))
                trace.addCard("Wonder Man, Hollywood Hero", p);
            if (mode.equals("two-wonders")) {
                // Both copies survive the legend rule.
                trace.addCard("Mirror Gallery", p);
                trace.addCard("Wonder Man, Hollywood Hero", p);
            }
            if (mode.equals("hulk") || mode.equals("stacking"))
                trace.addCard("Hulk, Gamma Goliath", p);
            boolean spirit = mode.contains("spirit") || mode.equals("opponent-turn");
            if (spirit) trace.addCard("Advancing the Spirit", p);
            Card b;
            if (fresh) {
                b =
                        g.getAction()
                                .moveTo(
                                        ZoneType.Battlefield,
                                        trace.addCardToZone("Brave Brawler", p, ZoneType.Hand),
                                        null,
                                        null);
            } else {
                b = trace.addCard("Brave Brawler", p);
                b.setTurnInZone(g.getPhaseHandler().getTurn() - 1);
            }
            Card second = spirit ? trace.addCard("Brave Brawler", p) : null;
            if (second != null) second.setTurnInZone(g.getPhaseHandler().getTurn() - 1);
            trace.finishSpyAction(g);
            boolean ok = activate(b, p, spirit && !mode.equals("spirit-paid"));
            state(mode, "activated", g, p, ok);
            if (ok && mode.equals("stifle")) {
                var target = g.getStack().peekAbility();
                if (!trace.cast(
                        trace.addCardToZone("Stifle", q, ZoneType.Hand),
                        q,
                        a -> a.getTargets().add(target))) throw new AssertionError(mode);
            }
            if (ok && mode.equals("blink")) {
                Card hand = g.getAction().moveTo(ZoneType.Hand, b, null, null);
                b = g.getAction().moveTo(ZoneType.Battlefield, hand, null, null);
            }
            trace.finishStack(g);
            state(mode, "resolved", g, p, ok);
            boolean again = activate(second == null ? b : second, p, spirit);
            state(mode, "retry", g, p, again);
            trace.finishStack(g);
            boolean third = activate(b, p, false);
            trace.finishStack(g);
            state(mode, "third", g, p, third);
        }
    }
}
