package forge.ai;

import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.List;

final class PersistTrace {
    private static final String REDCAP = "Murderous Redcap";
    private static Card body(Player player, String name) {
        return player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.getName().equals(name)).findFirst().orElse(null);
    }
    private static void trace(String mode, String step, Game game, Player player, Player foe) {
        Card redcap = body(player, REDCAP);
        String stats = redcap == null ? "gone" : redcap.getNetPower()+"/"+redcap.getCounters(CounterEnumType.M1M1);
        System.out.printf("TRACE persist-%s-%s|%d|%d|%s|%d|%d|%d%n", mode,step,game.getStack().size(),
                foe.getLife(),stats,player.getScryThisTurn(),player.getCardsIn(ZoneType.Hand).size(),
                player.getCardsIn(ZoneType.Graveyard).size());
    }
    private static void resolve(CastingTrace t, Game g) {
        g.getStack().resolveStack();
        t.finishSpyAction(g);
    }
    static long benchmark(CastingTrace t) {
        Game g=t.initAndCreateGame();
        Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
        p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
        t.fillLibrary(p,4); t.fillLibrary(q,4);
        Card seer=t.addCard("Viscera Seer",p);
        t.addCard("Melira, Sylvok Outcast",p);
        t.addCard(REDCAP,p);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p); t.finishSpyAction(g);
        long start=System.nanoTime();
        for (int i=0;i<4;i++) {
            var scry=seer.getSpellAbilities().stream().filter(a->a.getApi()==ApiType.Scry).findFirst().orElseThrow();
            scry.setActivatingPlayer(p);
            if (!((PlayerControllerAi)p.getController()).playWithRollback(scry,null)) throw new AssertionError("scry cost");
            t.finishSpyAction(g);
            t.finishStack(g);
        }
        long elapsed=System.nanoTime()-start;
        Card redcap=body(p,REDCAP);
        if (p.getScryThisTurn()!=4 || q.getLife()!=12 || p.getLife()!=20 || redcap==null ||
            redcap.getNetPower()!=2 || redcap.getCounters(CounterEnumType.M1M1)!=0 || !p.getCardsIn(ZoneType.Graveyard).isEmpty()
            || p.getCardsIn(ZoneType.Library).size()!=4 || !g.getStack().isEmpty()) throw new AssertionError("persist benchmark result");
        return elapsed;
    }
    static void run(CastingTrace t) {
        for (String mode : List.of("melira","counter","grow-stay","grow-leave","grow-phase","two-visits")) {
            Game g = t.initAndCreateGame();
            Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
            t.fillLibrary(p,4); t.fillLibrary(q,4);
            t.addCards("Swamp",4,p); t.addCard("Forest",p); t.addCard("Island",p);
            boolean outlet = !mode.startsWith("grow-");
            if (outlet) t.addCard("Viscera Seer",p);
            if (mode.equals("melira")) t.addCard("Melira, Sylvok Outcast",p);
            Card redcap=t.addCardToZone(REDCAP,p,ZoneType.Hand);
            Card growth = mode.startsWith("grow-") || mode.equals("two-visits")
                    ? t.addCardToZone("Giant Growth",p,ZoneType.Hand) : null;
            Card bounce = mode.equals("grow-leave") ? t.addCardToZone("Unsummon",p,ZoneType.Hand) : null;
            Card phase=mode.equals("grow-phase") ? t.addCardToZone("Reality Ripple",p,ZoneType.Hand) : null;
            if (phase != null) t.addCard("Island",p);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p); t.finishSpyAction(g);
            if (!t.cast(redcap,p,null)) throw new AssertionError("Redcap cast");
            resolve(t,g);
            trace(mode,"entered",g,p,q);
            if (growth != null) {
                if (!t.cast(growth,p,sa -> sa.getTargets().add(body(p,REDCAP)))) throw new AssertionError("Giant Growth");
                resolve(t,g); trace(mode,"grown",g,p,q);
            }
            if (phase != null) {
                if (!t.cast(phase,p,sa -> sa.getTargets().add(body(p,REDCAP)))) throw new AssertionError("Reality Ripple");
                resolve(t,g); trace(mode,"phased-out",g,p,q);
            }
            if (bounce != null) {
                if (!t.cast(bounce,p,sa -> sa.getTargets().add(body(p,REDCAP)))) throw new AssertionError("Unsummon");
                resolve(t,g); trace(mode,"returned-to-hand",g,p,q);
            }
            if (!mode.equals("two-visits")) {
                resolve(t,g);
                trace(mode,"first-damage",g,p,q);
            }
            if (outlet) {
                for (int i=0;i<2;i++) {
                    if (mode.equals("two-visits") && i>0) break;
                    // Prescribe which creature pays the cost. The released payer handles the sacrifice.
                    body(p,REDCAP).setSVar("SacMe","6");
                    var scry = body(p,"Viscera Seer").getSpellAbilities().stream().filter(a->a.getApi()==ApiType.Scry).findFirst().orElseThrow();
                    scry.setActivatingPlayer(p);
                    if (!((PlayerControllerAi)p.getController()).playWithRollback(scry, null)) throw new AssertionError("Seer activation");
                    t.finishSpyAction(g);
                    if (body(p,REDCAP)!=null) throw new AssertionError("expected Redcap sacrifice in "+mode);
                    trace(mode,"paid"+i,g,p,q);
                    int j=0;
                    while (!g.getStack().isEmpty()) {
                        resolve(t,g); trace(mode,"resolve"+i+"-"+j++,g,p,q);
                    }
                }
            }
        }
    }
}
