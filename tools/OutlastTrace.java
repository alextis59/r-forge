package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;

final class OutlastTrace {
    static void run(CastingTrace t) {
        for (String mode : List.of("normal","trigger-stifled","ability-stifled","bounce","doubled","no-counters")) {
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1),q=g.getPlayers().get(0);
            p.setTeam(1);q.setTeam(0); p.setLife(20,null);q.setLife(20,null);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            Card host=t.addCard("Herald of Anafenza",p);host.setSickness(false);
            if(mode.equals("doubled"))t.addCard("Doubling Season",p);
            if(mode.equals("no-counters"))t.addCard("Solemnity",q);
            t.addCards("Plains",3,p);t.addCard("Island",q);
            t.finishSpyAction(g);
            var ability=host.getSpellAbilities().stream().filter(SpellAbility::isActivatedAbility).findFirst().orElseThrow().copy();
            ability.setActivatingPlayer(p);
            if(!((PlayerControllerAi)p.getController()).playWithRollback(ability,null))throw new AssertionError(mode);
            t.finishSpyAction(g);CastingTrace.traceCreatureBoard("outlast-"+mode,"activated",g,p,q);
            if(mode.endsWith("stifled")){
                SpellAbility target=g.getStack().iterator().next().getSpellAbility();
                if(mode.equals("ability-stifled")) {
                    for(var item:g.getStack()) if(item.getSpellAbility().isActivatedAbility())target=item.getSpellAbility();
                }
                final SpellAbility chosen=target;
                if(!t.cast(t.addCardToZone("Stifle",q,ZoneType.Hand),q,sa->sa.getTargets().add(chosen)))throw new AssertionError(mode);
                g.getStack().resolveStack();t.finishSpyAction(g);
            }
            if(mode.equals("bounce")){if(!t.cast(t.addCardToZone("Unsummon",q,ZoneType.Hand),q,sa->sa.getTargets().add(host))) throw new AssertionError(mode);g.getStack().resolveStack();t.finishSpyAction(g);}
            if(!g.getStack().isEmpty()){g.getStack().resolveStack();t.finishSpyAction(g);}
            CastingTrace.traceCreatureBoard("outlast-"+mode,"first",g,p,q);
            t.finishStack(g);CastingTrace.traceCreatureBoard("outlast-"+mode,"done",g,p,q);
        }
    }
}
