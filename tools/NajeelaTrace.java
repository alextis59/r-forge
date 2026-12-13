package forge.ai;

import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.combat.Combat;
import forge.game.combat.CombatUtil;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.List;

final class NajeelaTrace {
    private static void trace(String mode, String step, Game game, Player attacker) {
        var cards = attacker.getCardsIn(ZoneType.Battlefield);
        System.out.printf("TRACE najeela-%s-%s|%d|%d|%d|%d|%d|%d%n", mode, step, game.getStack().size(),
                cards.stream().filter(Card::isToken).count(),
                cards.stream().filter(c -> game.getCombat().isAttacking(c)).count(),
                cards.stream().filter(c -> c.isCreature() && c.isTapped()).count(),
                cards.stream().filter(c -> c.hasKeyword("Trample") && c.hasKeyword("Lifelink") && c.hasKeyword("Haste")).count(),
                cards.stream().filter(c -> c.isLand() && c.isTapped()).count());
    }

    static void run(CastingTrace t) {
        final String name = "Najeela, the Blade-Blossom";
        for (String mode : List.of("allied", "enemy", "nonwarrior", "double", "lost", "stifle-token",
                                    "extra", "stifle-extra", "lost-extra", "no-attack")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            p.setLife(20, null); q.setLife(20, null);
            t.fillLibrary(p, 4); t.fillLibrary(q, 4);
            Card host = t.addCard(name, mode.equals("enemy") ? q : p);
            Card attacker = mode.equals("enemy") ? t.addCard("Elvish Warrior", p) :
                    mode.equals("nonwarrior") ? t.addCard("Grizzly Bears", p) : host;
            if (mode.equals("double")) t.addCard("Doubling Season", p);
            for (String land : List.of("Plains","Island","Swamp","Mountain","Forest")) t.addCard(land, p);
            t.addCard("Island", q);
            var phases = g.getPhaseHandler();
            phases.devModeSet(PhaseType.COMBAT_DECLARE_ATTACKERS, p);
            var combat = new Combat(p);
            phases.setCombat(combat);
            t.finishSpyAction(g);
            if (!mode.equals("no-attack")) {
                combat.addAttacker(attacker, q);
                attacker.setTapped(true);
                CombatUtil.checkDeclaredAttacker(g, attacker, combat, true);
                t.finishSpyAction(g);
            }
            trace(mode, "declare", g, p);
            if (mode.equals("lost")) g.getAction().moveToHand(host, null);
            if (mode.equals("stifle-token")) counter(t, g, q);
            t.finishStack(g);
            trace(mode, "tokens", g, p);
            if (!mode.contains("extra") && !mode.equals("no-attack")) continue;
            var activation = host.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.UntapAll).findFirst().orElseThrow();
            activation.setActivatingPlayer(p);
            boolean early = SpellApiToAi.Converter.get(activation).canPlayWithSubs(p, activation).willingToPlay();
            phases.devModeSet(PhaseType.COMBAT_END, p, false);
            boolean late = SpellApiToAi.Converter.get(activation).canPlayWithSubs(p, activation).willingToPlay();
            System.out.printf("TRACE najeela-%s-ai|%s|%s%n", mode, early, late);
            if (!((PlayerControllerAi)p.getController()).playWithRollback(activation, null)) throw new AssertionError(mode);
            trace(mode, "paid", g, p);
            if (mode.equals("lost-extra")) g.getAction().moveToHand(host, null);
            if (mode.equals("stifle-extra")) counter(t, g, q);
            t.finishStack(g);
            trace(mode, "resolved", g, p);
            System.out.printf("TRACE najeela-%s-another-combat|%s%n", mode, phases.hasExtraPhaseAfter(PhaseType.COMBAT_END, PhaseType.COMBAT_BEGIN));
        }
        anthems(t);
    }

    private static String creatures(Player player) {
        return String.join(",", player.getCreaturesInPlay().stream().map(c -> (c.isToken() ? "token" : c.getName())
                + "=" + c.getNetPower() + "/" + c.getNetToughness() + "/" + c.hasKeyword("Vigilance") + "/" + c.hasKeyword("Haste")).sorted().toList());
    }

    private static void anthems(CastingTrace t) {
        for (String name : List.of("Chief of the Edge", "Chief of the Scale", "Goblin Chieftain", "Intangible Virtue",
                                   "Captain of the Watch", "Elesh Norn, Grand Cenobite", "Kaervek, the Spiteful")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            p.setLife(20, null); q.setLife(20, null);
            for (Player side : List.of(p,q)) {
                t.addCard("Changeling Outcast", side);
                t.addCard("Elvish Warrior", side);
                t.addCard("Darksteel Myr", side);
            }
            for (String land : List.of("Plains","Swamp","Mountain","Forest")) t.addCards(land, 5, p);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            t.finishSpyAction(g);
            for (String spell : List.of("Raise the Alarm", name)) {
                if (!t.cast(t.addCardToZone(spell,p,ZoneType.Hand),p,null)) throw new AssertionError(spell);
                t.finishStack(g);
            }
            System.out.printf("TRACE warrior-anthem-%s-active|%s|%s%n", name, creatures(p), creatures(q));
            Card host = p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getName().equals(name)).findFirst().orElseThrow();
            g.getAction().moveToHand(host,null);
            t.finishSpyAction(g);
            System.out.printf("TRACE warrior-anthem-%s-removed|%s|%s%n", name, creatures(p), creatures(q));
        }
    }

    private static void counter(CastingTrace t, Game g, Player player) {
        var target = g.getStack().peekAbility();
        if (!t.cast(t.addCardToZone("Stifle", player, ZoneType.Hand), player, a -> a.getTargets().add(target))) {
            throw new AssertionError("Stifle on Najeela");
        }
    }
}
