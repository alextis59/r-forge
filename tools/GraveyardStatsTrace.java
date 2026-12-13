package forge.ai;

import forge.ai.simulation.GameCopier;
import forge.game.Game;
import forge.game.card.Card;
import forge.game.combat.Combat;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.List;

final class GraveyardStatsTrace {
    private static void trace(String mode, String step, Game g, Player p, Player q) {
        var stats = p.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.getName().endsWith("goyf"))
                .map(c -> c.getName() + "=" + c.getNetPower() + "/" + c.getNetToughness()).sorted().toList();
        var zones = List.of(ZoneType.Hand, ZoneType.Graveyard, ZoneType.Exile).stream()
                .map(z -> String.join(",",p.getCardsIn(z).stream().map(Card::getName).sorted().toList())).toList();
        System.out.printf("TRACE grave-stats-%s-%s|%s|%d/%d|%d|%d|%s%n",mode,step,String.join(",",stats),
                p.getLife(),q.getLife(),g.getStack().size(),p.getCardsIn(ZoneType.Library).size(),String.join("|",zones));
    }

    static void run(CastingTrace t) {
        for (String mode : List.of("mill","exile","stifle","blocked","source-left")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            p.setLife(20,null); q.setLife(20,null);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            t.addCardToZone("Forest",p,ZoneType.Graveyard);
            t.addCardToZone("Shock",q,ZoneType.Graveyard);
            t.addCardToZone("Grizzly Bears",p,ZoneType.Library);
            t.addCardToZone("Island",p,ZoneType.Library);
            t.addCardToZone("Plains",p,ZoneType.Library);
            Card attacker=t.addCard("Barrowgoyf",p);
            t.addCard("Tarmogoyf",p);
            t.addCard("Lhurgoyf",p);
            Card blocker=mode.equals("blocked") ? t.addCard("Grizzly Bears",q) : null;
            if (mode.equals("exile")) t.addCard("Leyline of the Void",q);
            if (mode.equals("stifle")) t.addCard("Island",q);
            attacker.setSickness(false);
            t.finishSpyAction(g);
            trace(mode,"initial",g,p,q);
            Game copy = new GameCopier(g).makeCopy();
            trace(mode,"copy",copy,copy.getPlayers().get(1),copy.getPlayers().get(0));
            g.getPhaseHandler().devModeSet(PhaseType.COMBAT_DECLARE_ATTACKERS,p);
            Combat combat=new Combat(p);
            g.getPhaseHandler().setCombat(combat);
            combat.addAttacker(attacker,q); attacker.setTapped(true);
            g.getPhaseHandler().devModeSet(PhaseType.COMBAT_DECLARE_BLOCKERS,p,false);
            if (blocker!=null) combat.addBlocker(attacker,blocker);
            combat.setBlocked(attacker,blocker!=null);
            combat.orderBlockersForDamageAssignment(); combat.orderAttackersForDamageAssignment();
            g.getPhaseHandler().devModeSet(PhaseType.COMBAT_DAMAGE,p,false);
            combat.assignCombatDamage(false); combat.dealAssignedDamage(); t.finishSpyAction(g);
            trace(mode,"damage",g,p,q);
            if (mode.equals("stifle")) {
                var target = g.getStack().peekAbility();
                if (!t.cast(t.addCardToZone("Stifle",q,ZoneType.Hand),q,sa -> sa.getTargets().add(target)))
                    throw new AssertionError("counter mill");
            }
            if (mode.equals("source-left")) { g.getAction().moveToHand(attacker,null); t.finishSpyAction(g); }
            t.finishStack(g);
            trace(mode,"resolved",g,p,q);
        }
        Game g=t.initAndCreateGame();
        Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
        p.setTeam(1); q.setTeam(0);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
        t.addCardToZone("Memnite",q,ZoneType.Graveyard);
        t.addCardToZone("Forest",p,ZoneType.Graveyard);
        t.addCardToZone("Tarmogoyf",p,ZoneType.Hand);
        Card barrow=t.addCard("Barrowgoyf",p);
        t.finishSpyAction(g);
        g.getAction().moveToHand(barrow,null); t.finishSpyAction(g);
        t.addCardToZone("Shock",q,ZoneType.Graveyard); t.finishSpyAction(g);
        zoneStats(g,p,"live");
        Game copy=new GameCopier(g).makeCopy();
        zoneStats(copy,copy.getPlayers().get(1),"copy");
        Game unsettled=t.initAndCreateGame();
        Player player=unsettled.getPlayers().get(1);
        unsettled.getPhaseHandler().devModeSet(PhaseType.MAIN1,player);
        Card anthem=t.addCard("Glorious Anthem",player);
        t.addCard("Walking Ballista",player);
        t.finishSpyAction(unsettled);
        anthem.getZone().remove(anthem);
        Player settled=new GameCopier(unsettled).makeCopy().getPlayers().get(1);
        System.out.printf("TRACE grave-stats-state-check|%d/%d|%d/%d%n",
            player.getCardsIn(ZoneType.Battlefield).size(),player.getCardsIn(ZoneType.Graveyard).size(),
            settled.getCardsIn(ZoneType.Battlefield).size(),settled.getCardsIn(ZoneType.Graveyard).size());
        anthemCopies(t);
    }

    private static void anthemCopies(CastingTrace t) {
        Game g=t.initAndCreateGame();
        Player p=g.getPlayers().get(1);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
        Card anthem=t.addCard("Glorious Anthem",p);
        Card levitation=t.addCard("Levitation",p);
        t.addCard("Glorious Anthem",p);
        t.addCard("Walking Ballista",p);
        t.finishSpyAction(g);
        anthem.getZone().remove(anthem);
        levitation.getZone().remove(levitation);
        Game copy=new GameCopier(g).makeCopy();
        Player branch=copy.getPlayers().get(1);
        anthemState("copy",branch);
        anthemState("nested",new GameCopier(copy).makeCopy().getPlayers().get(1));
        t.addCard("Grizzly Bears",branch);
        t.finishSpyAction(copy);
        anthemState("new-recipient",branch);
        Card live=branch.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.getName().equals("Glorious Anthem")).findFirst().orElseThrow();
        copy.getAction().moveToHand(live,null);
        t.finishSpyAction(copy);
        anthemState("lost-mapped-source",branch);
        Card ballista=branch.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.getName().equals("Walking Ballista")).findFirst().orElseThrow();
        Card returned=copy.getAction().moveToHand(ballista,null);
        copy.getAction().moveToPlay(returned,branch,null,forge.game.ability.AbilityKey.newMap());
        t.finishSpyAction(copy);
        anthemState("new-visit",branch);
        p.getZone(ZoneType.Hand).add(anthem);
        anthemState("mapped-to-hand",new GameCopier(g).makeCopy().getPlayers().get(1));
        t.finishSpyAction(g);
        anthemState("live-state-check",p);
    }

    private static void anthemState(String stage, Player p) {
        var stats=p.getCreaturesInPlay().stream().map(c -> c.getName()+"="+c.getNetPower()+"/"
                +c.getNetToughness()+"/"+c.hasKeyword(Keyword.FLYING)).sorted().toList();
        var grave=p.getCardsIn(ZoneType.Graveyard).stream().map(Card::getName).sorted().toList();
        System.out.printf("TRACE copied-anthem-%s|%s|%s%n",stage,String.join(",",stats),String.join(",",grave));
    }
    private static void zoneStats(Game g, Player p, String stage) {
        var hand=p.getCardsIn(ZoneType.Hand).stream().map(c -> c.getName()+"="+c.getNetPower()+"/"+c.getNetToughness()).sorted().toList();
        var left=g.getLeftBattlefieldThisTurn().stream().map(c -> c.getName()+"="+c.getNetPower()+"/"+c.getNetToughness()).toList();
        System.out.printf("TRACE grave-stats-zones-%s|%s|%s%n",stage,String.join(",",hand),String.join(",",left));
    }

    static void benchmark(CastingTrace t) {
        Game g=t.initAndCreateGame();
        Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
        p.setTeam(1); q.setTeam(0);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
        t.addCardToZone("Memnite",q,ZoneType.Graveyard);
        t.addCardToZone("Forest",p,ZoneType.Graveyard);
        t.addCard("Barrowgoyf",p);
        Card orphan=t.addCard("Tarmogoyf",p);
        for(int i=0;i<30;i++) {
            t.addCardToZone("Forest",p,ZoneType.Library);
            t.addCardToZone("Swamp",q,ZoneType.Library);
        }
        t.finishSpyAction(g);
        orphan.getZone().remove(orphan);
        g.getStaticEffects().getStaticEffect(orphan.getStaticAbilities().iterator().next());
        for(int round=-1;round<7;round++) {
            long start=System.nanoTime();
            for(int i=0;i<100;i++) {
                var board=new GameCopier(g).makeCopy().getCardsIn(ZoneType.Battlefield);
                if(board.size()!=1 || board.get(0).getNetPower()!=3 || board.get(0).getNetToughness()!=4)
                    throw new AssertionError("incorrect copied graveyard characteristics");
            }
            if(round>=0) System.out.println("BENCH "+(System.nanoTime()-start));
        }
    }
}
