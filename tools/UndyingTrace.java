package forge.ai;

import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.stream.Collectors;

final class UndyingTrace {
    private static String board(Player p) {
        return p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> !c.isLand())
                .map(c -> c.getName()+":"+c.getCounters(CounterEnumType.P1P1)+":"+c.hasKeyword("Undying"))
                .sorted().collect(Collectors.joining(","));
    }
    private static String names(Player p,ZoneType z) {
        return p.getCardsIn(z).stream().map(Card::getName).sorted().collect(Collectors.joining(","));
    }
    private static void state(String label,String step,Game g,Player p,Player q) {
        System.out.printf("TRACE undying-%s-%s|%d|%d|%s|%s|%s|%s|%s%n",label,step,g.getStack().size(),
                p.getLife(),board(p),board(q),names(p,ZoneType.Graveyard),names(q,ZoneType.Graveyard),names(q,ZoneType.Hand));
    }
    static void run(CastingTrace t, Path fixtures) throws Exception {
        for (String line : Files.readAllLines(fixtures)) {
            if (line.startsWith("#")) continue;
            String[] f=line.split("\t");
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1),q=g.getPlayers().get(0);
            p.setTeam(1);q.setTeam(0);p.setLife(20,null);q.setLife(20,null);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,q);
            t.addCard(f[0],p);
            Card source=t.addCard(f[1],q);
            source.setSickness(false);
            t.addCard("Island",q);
            Card response=f[2].equals("pass")?null:t.addCardToZone(f[2],q,ZoneType.Hand);
            t.finishSpyAction(g);
            var shot=source.getSpellAbilities().stream().filter(a -> a.isActivatedAbility() && a.getApi()==ApiType.DealDamage).findFirst().orElseThrow();
            shot.setActivatingPlayer(q);
            if (!((PlayerControllerAi)q.getController()).playWithRollback(shot,a->a.getTargets().add(p))) throw new AssertionError(f[1]);
            if (f[2].equals("Unsummon")) {
                if (!t.cast(response,q,a->a.getTargets().add(source))) throw new AssertionError("Unsummon");
                g.getStack().resolveStack();t.finishSpyAction(g);
            }
            g.getStack().resolveStack();t.finishSpyAction(g);
            String label=String.join("-",f);
            state(label,"hit",g,p,q);
            if (f[2].equals("Stifle")) {
                var trigger=g.getStack().peekAbility();
                if (!t.cast(response,q,a->a.getTargets().add(trigger))) throw new AssertionError("Stifle");
            }
            t.finishStack(g);state(label,"done",g,p,q);
        }
        for (boolean first : new boolean[]{false,true}) {
            Game g=t.initAndCreateGame();Player p=g.getPlayers().get(1),q=g.getPlayers().get(0);
            p.setTeam(1);q.setTeam(0);p.setLife(20,null);q.setLife(20,null);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            Card lord=t.addCard("Mikaeus, the Unhallowed",p);
            t.addCard("Grizzly Bears",p);t.addCard("Prodigal Pyromancer",p);
            t.addCard("Young Wolf",q);t.addCards("Plains",4,p);
            Card wrath=t.addCardToZone("Wrath of God",p,ZoneType.Hand);
            t.finishSpyAction(g);
            if (first) {g.getAction().moveToHand(lord,null);t.finishSpyAction(g);}
            String label="wrath-"+first;state(label,"board",g,p,q);
            if (!t.cast(wrath,p,null)) throw new AssertionError("Wrath");
            g.getStack().resolveStack();t.finishSpyAction(g);state(label,"wrath",g,p,q);
            t.finishStack(g);state(label,"done",g,p,q);
        }
    }
}
