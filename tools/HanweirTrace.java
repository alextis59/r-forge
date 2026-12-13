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
import java.util.stream.Collectors;

final class HanweirTrace {
    private static String cards(Player p, ZoneType z) {
        return p.getCardsIn(z).stream().map(Card::getName).sorted().collect(Collectors.joining(","));
    }

    private static void trace(String mode, String step, Game g, Player p) {
        String creatures = p.getCreaturesInPlay().stream().map(c -> c.getName() + "/" + c.getNetPower()
            + "/" + c.getNetToughness() + "/" + c.hasKeyword("Haste") + "/" + c.isTapped() + "/"
            + (g.getCombat() != null && g.getCombat().isAttacking(c))).sorted().collect(Collectors.joining(","));
        System.out.printf("TRACE hanweir-%s-%s|%s|%s|%s|%s|%d|%d%n", mode, step, creatures,
            cards(p, ZoneType.Exile), cards(p, ZoneType.Hand), cards(p, ZoneType.Graveyard),
            p.getLandsInPlay().stream().filter(Card::isTapped).count(), g.getStack().size());
    }

    static void run(CastingTrace t) {
        for (String mode : List.of("meld", "missing", "partner-gone", "land-gone", "counter",
                "attack-front", "attack-back", "attack-lost", "attack-counter", "haste", "wrong-owner", "bounce")) {
            Game game = t.initAndCreateGame();
            Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            Card land = t.addCard("Hanweir Battlements",p);
            Card garrison = mode.equals("missing") ? null : t.addCard("Hanweir Garrison",mode.equals("wrong-owner") ? q : p);
            t.addCards("Mountain",5,p);
            t.addCard("Island",q);
            t.finishSpyAction(game);
            if (!mode.equals("attack-front")) {
                var api = mode.equals("haste") ? ApiType.Pump : ApiType.Meld;
                var ability = land.getSpellAbilities().stream().filter(a -> a.getApi() == api).findFirst().orElseThrow();
                ability.setActivatingPlayer(p);
                if (!((PlayerControllerAi)p.getController()).playWithRollback(ability, sa -> {
                    if (mode.equals("haste")) sa.getTargets().add(garrison);
                })) throw new AssertionError(mode);
                trace(mode,"paid",game,p);
                if (mode.equals("partner-gone")) game.getAction().moveToHand(garrison, null);
                if (mode.equals("land-gone")) game.getAction().moveToHand(land, null);
                if (mode.equals("counter")) stifle(t,game,q);
                t.finishStack(game);
                trace(mode,"resolved",game,p);
            }
            if (mode.startsWith("attack")) {
                Card attacker = p.getCreaturesInPlay().getFirst();
                var phases = game.getPhaseHandler();
                phases.devModeSet(PhaseType.COMBAT_DECLARE_ATTACKERS,p);
                Combat combat = new Combat(p);
                phases.setCombat(combat);
                game.getTriggerHandler().resetActiveTriggers();
                combat.addAttacker(attacker,q);
                attacker.setTapped(true);
                CombatUtil.checkDeclaredAttacker(game,attacker,combat,true);
                t.finishSpyAction(game);
                trace(mode,"declare",game,p);
                if (mode.equals("attack-lost")) game.getAction().moveToHand(attacker,null);
                if (mode.equals("attack-counter")) stifle(t,game,q);
                t.finishStack(game);
                trace(mode,"tokens",game,p);
            }
            if (mode.equals("bounce")) {
                Card attacker = p.getCreaturesInPlay().getFirst();
                if (!t.cast(t.addCardToZone("Unsummon",q,ZoneType.Hand),q,sa -> sa.getTargets().add(attacker))) throw new AssertionError(mode);
                t.finishStack(game);
                trace(mode,"departed",game,p);
            }
        }
    }

    private static void stifle(CastingTrace t, Game game, Player q) {
        var ability = game.getStack().peekAbility();
        if (!t.cast(t.addCardToZone("Stifle",q,ZoneType.Hand),q,sa -> sa.getTargets().add(ability))) throw new AssertionError("Stifle");
    }
}
