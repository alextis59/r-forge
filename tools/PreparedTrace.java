package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.List;

final class PreparedTrace {
    private static void trace(String mode, String step, Game game, Player p) {
        Card host = p.getCreaturesInPlay().stream().findFirst().orElse(null);
        var exile = p.getCardsIn(ZoneType.Exile);
        var stack = game.getStack();
        System.out.printf("TRACE prepared-%s-%s|%b|%s|%d|%d|%s|%s|%d%n", mode,step,
                host != null && host.isPrepared(),
                String.join(",", exile.stream().map(Card::getName).sorted().toList()),
                p.getCardsIn(ZoneType.Command).stream().filter(c -> c.getName().endsWith("Prepared Spell")).count(),
                stack.size(), stack.isEmpty() ? "" : stack.peekAbility().getHostCard().getName(),
                String.join(",",p.getCardsIn(ZoneType.Graveyard).stream().map(Card::getName).sorted().toList()),
                p.getManaPool().totalMana());
    }
    private static void ideation(CastingTrace t) {
        for (String mode : List.of("seven", "eight", "nine", "prepared", "stifled", "lost-card")) {
            Game game = t.initAndCreateGame();
            Player caster = game.getPlayers().get(1), defender = game.getPlayers().get(0);
            caster.setTeam(1);
            defender.setTeam(0);
            t.addCards("Island", 6, caster);
            t.addCard("Island", defender);
            for (int i = 0; i < 10; i++) t.addCardToZone("Plains", caster, ZoneType.Library);
            int payment = switch (mode) { case "seven" -> 7; case "nine" -> 9; default -> 8; };
            for (int i = 0; i < payment; i++) t.addCardToZone("Swamp", caster, ZoneType.Graveyard);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, caster);
            if (!t.cast(t.addCardToZone("Emeritus of Ideation", caster, ZoneType.Hand), caster, null)) {
                throw new AssertionError(mode);
            }
            t.finishStack(game);
            Card host = caster.getCreaturesInPlay().getFirst();
            if (!mode.equals("prepared")) {
                var spell = host.getPreparedSpell().getAllPossibleAbilities(caster, false).stream()
                        .filter(a -> a.isSpell() && a.getMayPlay() != null).findFirst().orElseThrow();
                spell.setActivatingPlayer(caster);
                if (!((PlayerControllerAi) caster.getController()).playWithRollback(spell, a -> a.getTargets().add(caster))) {
                    throw new AssertionError(mode);
                }
                t.finishStack(game);
            }
            host.setSickness(false);
            game.getPhaseHandler().devModeSet(PhaseType.COMBAT_DECLARE_ATTACKERS, caster);
            var combat = new forge.game.combat.Combat(caster);
            game.getPhaseHandler().setCombat(combat);
            t.finishSpyAction(game);
            combat.addAttacker(host, defender);
            forge.game.combat.CombatUtil.checkDeclaredAttacker(game, host, combat, true);
            t.finishSpyAction(game);
            System.out.printf("TRACE ideation-%s-attack|%d|%b|%d%n", mode, game.getStack().size(),
                    host.isPrepared(), caster.getCardsIn(ZoneType.Graveyard).size());
            if (mode.equals("stifled")) {
                var trigger = game.getStack().peekAbility();
                if (!t.cast(t.addCardToZone("Stifle", defender, ZoneType.Hand), defender, a -> a.getTargets().add(trigger))) {
                    throw new AssertionError(mode);
                }
            } else if (mode.equals("lost-card")) {
                game.getAction().exile(caster.getCardsIn(ZoneType.Graveyard).getFirst(), null, forge.game.ability.AbilityKey.newMap());
            }
            t.finishStack(game);
            System.out.printf("TRACE ideation-%s-done|%d|%b|%d|%d|%d%n", mode, game.getStack().size(),
                    host.isPrepared(), caster.getCardsIn(ZoneType.Graveyard).size(),
                    caster.getCardsIn(ZoneType.Exile).size(), caster.getCardsIn(ZoneType.Hand).size());
        }
    }

    static void run(CastingTrace t) {
        for (String mode : List.of("resolve","counter","bounce","respond","short")) {
            Game game=t.initAndCreateGame();
            Player p=game.getPlayers().get(1), q=game.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            t.addCards("Mountain",mode.equals("short") ? 5 : 6,p);
            t.addCards("Island",2,q);
            Card permanent=t.addCardToZone("Blazing Firesinger",p,ZoneType.Hand);
            if (!t.cast(permanent,p,null)) throw new AssertionError(mode);
            t.finishStack(game);
            trace(mode,"entered",game,p);
            Card host=p.getCreaturesInPlay().getFirst();
            if (mode.equals("bounce")) {
                if (!t.cast(t.addCardToZone("Unsummon",q,ZoneType.Hand),q,aim->aim.getTargets().add(host))) throw new AssertionError(mode);
                game.getStack().resolveStack(); t.finishSpyAction(game);
            } else {
                var spell=host.getPreparedSpell();
                var sa=spell.getAllPossibleAbilities(p,false).stream().filter(a -> a.isSpell() && a.getMayPlay()!=null).findFirst().orElseThrow();
                sa.setActivatingPlayer(p);
                boolean cast=((PlayerControllerAi)p.getController()).playWithRollback(sa,null);
                if (cast==mode.equals("short")) throw new AssertionError(mode);
                t.finishSpyAction(game);
                trace(mode,"attempt",game,p);
                if (mode.equals("counter")) {
                    var target=game.getStack().peekAbility();
                    if (!t.cast(t.addCardToZone("Counterspell",q,ZoneType.Hand),q,a->a.getTargets().add(target))) throw new AssertionError(mode);
                } else if (mode.equals("respond")) {
                    if (!t.cast(t.addCardToZone("Unsummon",q,ZoneType.Hand),q,aim->aim.getTargets().add(host))) throw new AssertionError(mode);
                game.getStack().resolveStack(); t.finishSpyAction(game);
                }
            }
            t.finishStack(game);
            trace(mode,"done",game,p);
        }
        for (String mode : List.of("control", "phase")) {
            Game game=t.initAndCreateGame();
            Player p=game.getPlayers().get(1), q=game.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            t.addCards("Mountain",6,p);
            t.addCards("Island",5,q); t.addCards("Mountain",3,q);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            if (!t.cast(t.addCardToZone("Blazing Firesinger",p,ZoneType.Hand),p,null)) throw new AssertionError(mode);
            t.finishStack(game);
            Card host=p.getCreaturesInPlay().getFirst(), spell=host.getPreparedSpell();
            if (mode.equals("control")) {
                game.getPhaseHandler().devModeSet(PhaseType.MAIN1,q);
                if (!t.cast(t.addCardToZone("Mind Control",q,ZoneType.Hand),q,aim->aim.getTargets().add(host))) throw new AssertionError(mode);
                t.finishStack(game);
            } else {
                host.phase(false); t.finishSpyAction(game);
            }
            boolean first=spell.mayPlay(p).size()>0, second=spell.mayPlay(q).size()>0;
            System.out.printf("TRACE prepared-%s-permission|%b|%b|%b|%d%n",mode,first,second,host.isPrepared(),p.getCardsIn(ZoneType.Exile).size());
            if (mode.equals("phase")) {
                host.phase(false); t.finishSpyAction(game);
                System.out.printf("TRACE prepared-phase-returned|%b|%b%n",spell.mayPlay(p).size()>0,host.isPrepared());
            } else {
                var sa=spell.getAllPossibleAbilities(q,false).stream().filter(a->a.isSpell() && a.getMayPlay()!=null).findFirst().orElseThrow();
                sa.setActivatingPlayer(q);
                if (!((PlayerControllerAi)q.getController()).playWithRollback(sa,null)) throw new AssertionError(mode);
                t.finishStack(game);
                System.out.printf("TRACE prepared-control-cast|%b|%d|%d|%d%n",host.isPrepared(),p.getCardsIn(ZoneType.Exile).size(),q.getManaPool().totalMana(),p.getCardsIn(ZoneType.Command).stream().filter(c->c.getName().endsWith("Prepared Spell")).count());
            }
        }
        for (String mode : List.of("ordinary","idle","stifle","source-leaves","lands-seven","lands-eight","land-leaves")) {
            Game game=t.initAndCreateGame();
            Player p=game.getPlayers().get(1),q=game.getPlayers().get(0);
            p.setTeam(1);q.setTeam(0);
            boolean lands=mode.startsWith("land");
            t.addCards("Forest",mode.equals("lands-seven") ? 7 : 8,p); t.addCards("Island",2,q);
            Card host=t.addCard(lands ? "Emeritus of Abundance" : "Encouraging Aviator",p);
            game.getPhaseHandler().devModeSet(PhaseType.COMBAT_DECLARE_ATTACKERS,p);
            var combat=new forge.game.combat.Combat(p);
            game.getPhaseHandler().setCombat(combat); t.finishSpyAction(game);
            if (!mode.equals("idle")) {
                combat.addAttacker(host,q);
                forge.game.combat.CombatUtil.checkDeclaredAttacker(game,host,combat,true);
                t.finishSpyAction(game);
            }
            System.out.printf("TRACE prepared-attack-%s-announced|%d|%b%n",mode,game.getStack().size(),host.isPrepared());
            if (mode.equals("source-leaves")) game.getAction().moveToHand(host,null);
            if (mode.equals("land-leaves")) game.getAction().moveToHand(p.getLandsInPlay().getFirst(),null);
            if (mode.equals("stifle")) {
                var trigger=game.getStack().peekAbility();
                if (!t.cast(t.addCardToZone("Stifle",q,ZoneType.Hand),q,a->a.getTargets().add(trigger))) throw new AssertionError(mode);
            }
            t.finishStack(game);
            System.out.printf("TRACE prepared-attack-%s-done|%b|%s%n",mode,host.isPrepared(),String.join(",",p.getCardsIn(ZoneType.Exile).stream().map(Card::getName).sorted().toList()));
        }
        ideation(t);
    }
}
