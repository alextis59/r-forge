package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;

final class GraveyardCostTrace {
    static void run(CastingTrace t) {
        for (String name : List.of("Tolarian Terror","Cryptic Serpent","Ghoultree","Chitin Gravestalker","Nemesis of Mortals","Writhing Necromass")) {
            for (int cards : List.of(0,1,3,7,12)) {
                Game g=t.initAndCreateGame();
                Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
                String land = switch(name) {
                    case "Tolarian Terror","Cryptic Serpent" -> "Island";
                    case "Chitin Gravestalker","Writhing Necromass" -> "Swamp";
                    default -> "Forest";
                };
                t.addCards(land, 9, p);
                List<String> contents=List.of("Shock","Ponder","Grizzly Bears","Ornithopter","Island","Sol Ring");
                for (int i=0;i<cards;i++) t.addCardToZone(contents.get(i%contents.size()),p,ZoneType.Graveyard);
                for (String other : contents) t.addCardToZone(other,q,ZoneType.Graveyard);
                Card host=t.addCardToZone(name,p,ZoneType.Hand);
                g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p); t.finishSpyAction(g);
                if (!t.cast(host,p,null)) throw new AssertionError(name);
                long tapped = p.getCardsIn(ZoneType.Battlefield).stream().filter(c->c.isLand() && c.isTapped()).count();
                t.finishStack(g);
                System.out.printf("TRACE grave-cost-%s-%d|%d|%b%n",name,cards,tapped,g.findById(host.getId()).isInZone(ZoneType.Battlefield));
            }
        }
        for (int creatures : List.of(0, 1, 4, 7, 9)) {
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1);
            Card nemesis=t.addCard("Nemesis of Mortals",p);
            t.addCards("Forest",9,p);
            for (int i=0;i<creatures;i++) t.addCardToZone("Grizzly Bears",p,ZoneType.Graveyard);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p); t.finishSpyAction(g);
            SpellAbility ability=nemesis.getSpellAbilities().stream().filter(a->a.hasParam("Monstrosity")).findFirst().orElseThrow().copy();
            ability.setActivatingPlayer(p);
            if (!((PlayerControllerAi)p.getController()).playWithRollback(ability,null)) throw new AssertionError(creatures);
            t.finishStack(g);
            long tapped=p.getCardsIn(ZoneType.Battlefield).stream().filter(c->c.isLand() && c.isTapped()).count();
            System.out.printf("TRACE grave-cost-monstrous-%d|%d|%d|%b%n",creatures,tapped,nemesis.getCounters(CounterEnumType.P1P1),nemesis.isMonstrous());
        }
        for (String mode : List.of("land","artifact","friendly","opposing","untap","stun","removed")) {
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
            t.addCards("Island",2,p); t.addCards("Island",2,q);
            Card target=t.addCard(switch(mode){case "land" -> "Forest"; case "artifact" -> "Sol Ring"; default -> "Grizzly Bears";}, mode.equals("friendly")?p:q);
            if (mode.equals("untap") || mode.equals("stun")) target.setTapped(true);
            if (mode.equals("stun")) target.addCounterInternal(CounterEnumType.STUN,1,q,false,null,null);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p); t.finishSpyAction(g);
            if (!t.cast(t.addCardToZone("Twiddle",p,ZoneType.Hand),p,sa->sa.getTargets().add(target))) throw new AssertionError(mode);
            if (mode.equals("removed") && !t.cast(t.addCardToZone("Unsummon",q,ZoneType.Hand),q,sa->sa.getTargets().add(target))) throw new AssertionError(mode);
            if (mode.equals("untap") || mode.equals("stun")) {
                p.runWithController(()->t.finishStack(g),new PlayerControllerAi(g,p,p.getLobbyPlayer()) {
                    @Override public boolean chooseBinary(SpellAbility sa, String message, BinaryChoiceType kind, Boolean defaultValue) {return false;}
                });
            } else t.finishStack(g);
            Card current=g.findById(target.getId());
            System.out.printf("TRACE twiddle-%s|%b|%b|%d%n", mode,current.isInZone(ZoneType.Battlefield),current.isTapped(),current.getCounters(CounterEnumType.STUN));
        }
        for (String mode : List.of("mixed","other-order","first-gone","second-gone","both-gone","stun")) {
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
            t.addCards("Island",3,p); t.addCards("Island",3,q);
            Card first=t.addCard("Sporecap Spider",q), second=t.addCard("Grizzly Bears",q);
            first.setTapped(mode.equals("other-order")); second.setTapped(!mode.equals("other-order"));
            if (mode.equals("stun")) second.addCounterInternal(CounterEnumType.STUN,1,q,false,null,null);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p); t.finishSpyAction(g);
            if (!t.cast(t.addCardToZone("Toils of Night and Day",p,ZoneType.Hand),p,sa->{
                sa.getTargets().add(first); sa.getSubAbility().getTargets().add(second);
            })) throw new AssertionError(mode);
            for (Card target : List.of(first,second)) {
                if (mode.equals("both-gone") || target==first && mode.equals("first-gone") || target==second && mode.equals("second-gone")) {
                    if (!t.cast(t.addCardToZone("Unsummon",q,ZoneType.Hand),q,sa->sa.getTargets().add(target))) throw new AssertionError(mode);
                    g.getStack().resolveStack(); t.finishSpyAction(g);
                }
            }
            p.runWithController(()->t.finishStack(g),new PlayerControllerAi(g,p,p.getLobbyPlayer()) {
                @Override public boolean chooseBinary(SpellAbility sa, String message, BinaryChoiceType kind, Boolean def) {
                    return (sa.getTargetCard().equals(first)) != mode.equals("other-order");
                }
            });
            Card a=g.findById(first.getId()), b=g.findById(second.getId());
            System.out.printf("TRACE toils-%s|%b|%b|%b|%b|%d%n",mode,a.isInZone(ZoneType.Battlefield),a.isTapped(),b.isInZone(ZoneType.Battlefield),b.isTapped(),b.getCounters(CounterEnumType.STUN));
        }
    }
}
