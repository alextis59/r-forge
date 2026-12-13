package forge.ai;

import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;

final class DredgeDeckTrace {
    private static Game setup(CastingTrace t) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        p.setTeam(1); q.setTeam(0);
        p.setLife(20, null); q.setLife(20, null);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
        return g;
    }

    static void run(CastingTrace t) throws ReflectiveOperationException {
        var fixture = FlatMonteCarloDredgeLineTest.class.getDeclaredField("DREDGE_DECK");
        fixture.setAccessible(true);
        Object[] deck = (Object[]) fixture.get(null);
        var cards = new java.util.TreeMap<String,Integer>();
        for (int i=0; i<deck.length; i+=2) cards.merge((String)deck[i], (Integer)deck[i+1], Integer::sum);
        System.out.println("TRACE led-deck|" + String.join(",",cards.entrySet().stream()
                .map(e -> e.getValue()+" "+e.getKey()).toList()));
        for (String[] row : new String[][] {
            {"Anger","Volcanic Island","HASTE"}, {"Wonder","Tundra","FLYING"},
            {"Valor","Savannah","FIRST_STRIKE"}, {"Brawn","Taiga","TRAMPLE"},
            {"Filth","Underground Sea","LANDWALK"}
        }) {
            Game g = setup(t);
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            Card bear = t.addCard("Grizzly Bears", p), other = t.addCard("Grizzly Bears", q);
            Card incarnation = t.addCardToZone(row[0], p, ZoneType.Graveyard);
            t.addCard(row[1], q);
            Keyword k = Keyword.valueOf(row[2]);
            Runnable state = () -> System.out.printf("TRACE incarnation-%s|%b|%b%n", row[0],
                    bear.hasKeyword(k), other.hasKeyword(k));
            t.finishSpyAction(g); state.run();
            Card land = t.addCard(row[1], p);
            t.finishSpyAction(g); state.run();
            g.getAction().moveToHand(land, null);
            t.finishSpyAction(g); state.run();
            t.addCard(row[1], p);
            t.finishSpyAction(g); state.run();
            g.getAction().moveToHand(incarnation, null);
            t.finishSpyAction(g); state.run();
        }
        for (boolean stifle : new boolean[]{false,true}) {
            Game g = setup(t);
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            t.addCards("Mountain",5,p); t.addCard("Island",q);
            t.addCardToZone("Plains",p,ZoneType.Hand);
            for (int i=0; i<5; i++) t.addCardToZone("Forest",p,ZoneType.Library);
            Card ox = t.addCardToZone("Ox of Agonas",p,ZoneType.Hand);
            t.finishSpyAction(g);
            if (!t.cast(ox,p,null)) throw new AssertionError("casting Ox");
            g.getStack().resolveStack(); t.finishSpyAction(g);
            zones("ox-"+stifle+"-entered", g, p);
            if (stifle && !t.cast(t.addCardToZone("Stifle",q,ZoneType.Hand),q,sa -> sa.getTargets().add(g.getStack().peekAbility())))
                throw new AssertionError("Stifle on Ox");
            t.finishStack(g);
            zones("ox-"+stifle+"-resolved", g, p);
        }
        Game g = setup(t);
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        t.addCards("Swamp",4,p); t.addCards("Swamp",3,q);
        t.addCard("Shivan Dragon",q);
        Card rider = t.addCardToZone("Ashen Rider",p,ZoneType.Graveyard);
        t.finishSpyAction(g);
        if (!t.cast(t.addCardToZone("Dread Return",p,ZoneType.Hand),p,sa -> sa.getTargets().add(rider)))
            throw new AssertionError("Dread Return on Rider");
        g.getStack().resolveStack(); t.finishSpyAction(g);
        zones("rider-entered",g,q); t.finishStack(g); zones("rider-exiled",g,q);
        Card onBoard = p.getCardsIn(ZoneType.Battlefield).stream().filter(c->c.getName().equals("Ashen Rider")).findFirst().orElseThrow();
        if (!t.cast(t.addCardToZone("Murder",q,ZoneType.Hand),q,sa->sa.getTargets().add(onBoard)))
            throw new AssertionError("Murder on Rider");
        g.getStack().resolveStack(); t.finishSpyAction(g);
        zones("rider-died",g,q); t.finishStack(g); zones("rider-finished",g,q);

        for (String mode : new String[]{"mana","six","self","opponent"}) {
            Game duel = setup(t);
            Player owner = duel.getPlayers().get(1), rival = duel.getPlayers().get(0);
            Player target = mode.equals("opponent") ? rival : owner;
            Card coliseum = t.addCard("Cephalid Coliseum",owner);
            t.addCard("Island",owner);
            for (int i=0; i<(mode.equals("six")?6:7); i++) t.addCardToZone("Mountain",owner,ZoneType.Graveyard);
            for (int i=0; i<5; i++) t.addCardToZone("Forest",target,ZoneType.Library);
            t.finishSpyAction(duel);
            if (mode.equals("mana")) {
                var mana = coliseum.getManaAbilities().get(0);
                mana.setActivatingPlayer(owner);
                if (!((PlayerControllerAi)owner.getController()).playWithRollback(mana,null)) throw new AssertionError(mode);
            } else {
                var draw = coliseum.getSpellAbilities().stream().filter(sa->sa.getApi()==ApiType.Draw).findFirst().orElseThrow();
                draw.setActivatingPlayer(owner);
                if (draw.canPlay() && draw.getPayCosts().canPay(draw,owner,false)) {
                    if (!((PlayerControllerAi)owner.getController()).playWithRollback(draw,sa -> sa.getTargets().add(target)))
                        throw new AssertionError(mode);
                }
            }
            t.finishSpyAction(duel); zones("coliseum-"+mode+"-activated",duel,target);
            t.finishStack(duel); zones("coliseum-"+mode+"-resolved",duel,target);
        }
    }

    private static void zones(String label, Game g, Player p) {
        System.out.printf("TRACE led-%s|%d|%d|%d|%d|%d|%d|%s%n",label,g.getStack().size(),p.getLife(),
                p.getCardsIn(ZoneType.Hand).size(),p.getCardsIn(ZoneType.Library).size(),p.getCardsIn(ZoneType.Graveyard).size(),
                p.getCardsIn(ZoneType.Battlefield).size(),String.join(",",p.getCardsIn(ZoneType.Exile).stream().map(Card::getName).sorted().toList()));
    }
}
