package forge.ai;

import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.List;

final class UntapLandsTrace {
    private static void trace(String mode, String step, Game g, Player p) {
        var lands = p.getCardsIn(ZoneType.Battlefield);
        System.out.printf("TRACE untap-lands-%s-%s|%d|%d|%d|%d%n",mode,step,g.getStack().size(),
                lands.stream().filter(c -> c.isLand() && c.isTapped()).count(),
                lands.stream().filter(Card::isCreature).count(),p.getCardsIn(ZoneType.Hand).size());
    }
    static void run(CastingTrace t) {
        for (String mode : List.of("drake","whale","return","remove","stifle")) {
            Game g = t.initAndCreateGame();
            Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
            t.addCards("Island",8,p); t.addCard("Island",q);
            String name=mode.equals("drake") ? "Peregrine Drake" : mode.equals("whale") ? "Great Whale" : "Palinchron";
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p); t.finishSpyAction(g);
            if (!t.cast(t.addCardToZone(name,p,ZoneType.Hand),p,null)) throw new AssertionError(mode);
            t.finishSpyAction(g); trace(mode,"paid",g,p);
            g.getStack().resolveStack(); t.finishSpyAction(g); trace(mode,"entered",g,p);
            Card creature=p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isCreature).findFirst().orElseThrow();
            if (mode.equals("remove")) g.getAction().moveToHand(creature,null);
            if (mode.equals("stifle")) {
                var trigger=g.getStack().peekAbility();
                if (!t.cast(t.addCardToZone("Stifle",q,ZoneType.Hand),q,sa -> sa.getTargets().add(trigger))) throw new AssertionError(mode);
            }
            t.finishStack(g); trace(mode,"resolved",g,p);
            if (mode.equals("return")) {
                var bounce=creature.getSpellAbilities().stream().filter(sa -> sa.getApi()==ApiType.ChangeZone).findFirst().orElseThrow();
                for (int i=0;i<2;i++) {
                    bounce.setActivatingPlayer(p);
                    if (!((PlayerControllerAi)p.getController()).playWithRollback(bounce,sa -> {})) throw new AssertionError(mode);
                    t.finishSpyAction(g);
                }
                trace(mode,"twice",g,p); t.finishStack(g); trace(mode,"in-hand",g,p);
            }
        }
    }
}
