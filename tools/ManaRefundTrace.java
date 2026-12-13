package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.mana.Mana;
import forge.game.mana.ManaCostBeingPaid;
import forge.game.mana.ManaRefundService;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;

final class ManaRefundTrace {
    private static void trace(String mode, String step, Game g, Player p, Player q, boolean paid) {
        StringBuilder taps = new StringBuilder();
        for (Card c : p.getCardsIn(ZoneType.Battlefield)) taps.append(c.isTapped() ? '1' : '0');
        StringBuilder mana = new StringBuilder();
        for (Player owner : List.of(p,q)) {
            for (byte color : new byte[]{1,2,4,8,16,32}) mana.append(owner.getManaPool().getAmountOfColor(color));
            mana.append('/');
        }
        System.out.printf("TRACE mana-refund-%s-%s|%s|%s|%b|%d%n", mode,step,taps,mana,paid,g.getStack().size());
    }

    private static SpellAbility activate(Game g, Player owner, Card card) {
        SpellAbility ability=card.getManaAbilities().get(0);
        ability.setActivatingPlayer(owner);
        if (!ComputerUtil.playNoStack(owner,ability,g,false)) throw new AssertionError(card.getName());
        return ability;
    }

    private static void payment(CastingTrace t,String mode) {
        Game g=t.initAndCreateGame();
        Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
        p.setTeam(1); q.setTeam(0);
        String spell="Walking Corpse";
        String manaSource="Dimir Signet";
        if (mode.equals("coffers")) {spell="Hymn to Tourach";manaSource="Cabal Coffers";}
        if (mode.equals("sol")) {spell="Silvercoat Lion";manaSource="Sol Ring";}
        if (mode.equals("basic")) {spell="Dark Ritual";manaSource="Swamp";}
        if (mode.equals("high-tide")) {spell="Counterspell";manaSource="Island";}
        if (mode.equals("ancient-tomb")) {spell="Silvercoat Lion";manaSource="Ancient Tomb";}
        if (mode.equals("petal")) {spell="Walking Corpse";manaSource="Lotus Petal";}
        if (mode.equals("tower")) {spell="Silvercoat Lion";manaSource="Urza's Tower";}
        Card first=t.addCard(mode.equals("high-tide") ? "Island" : "Swamp",p);
        p.setLife(20,null); q.setLife(20,null);
        if (mode.equals("coffers")) t.addCard("Swamp",p);
        Card last=t.addCard(manaSource,p);
        Card host=t.addCardToZone(spell,p,ZoneType.Hand);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p); t.finishSpyAction(g);
        if (mode.equals("high-tide")) {
            if (!t.cast(t.addCardToZone("High Tide",p,ZoneType.Hand),p,null)) throw new AssertionError(mode);
            t.finishStack(g);
        }
        SpellAbility cast=host.getFirstSpellAbility();
        cast.setActivatingPlayer(p);
        ManaCostBeingPaid cost=new ManaCostBeingPaid(cast.getPayCosts().getTotalMana());
        trace(mode,"initial",g,p,q,cost.isPaid());
        if (mode.equals("prefloated")) activate(g,p,first);
        SpellAbility producer=activate(g,p,last);
        System.out.printf("TRACE mana-refund-%s-source|%b|%d%n",mode,producer.isUndoable(),p.getLife());
        trace(mode,"activated",g,p,q,cost.isPaid());
        p.getManaPool().payManaFromAbility(cast,cost,producer);
        trace(mode,"spent",g,p,q,cost.isPaid());
        new ManaRefundService(cast).refundManaPaid();
        trace(mode,"refund",g,p,q,false);
    }

    private static void discard(CastingTrace t,String spell,int hand,boolean self,PhaseType phase) {
        Game g=t.initAndCreateGame();
        Player p=g.getPlayers().get(1),q=g.getPlayers().get(0);
        p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
        t.addCards(spell.equals("Skullscorch") ? "Mountain" : "Swamp",4,p);
        Card host=t.addCardToZone(spell,p,ZoneType.Hand);
        Player target=self ? p:q;
        for(int i=0;i<hand;i++) t.addCardToZone("Plains",target,ZoneType.Hand);
        g.getPhaseHandler().devModeSet(phase,p); t.finishSpyAction(g);
        SpellAbility cast=host.getFirstSpellAbility();
        cast.setActivatingPlayer(p);
        boolean ai=((PlayerControllerAi)p.getController()).getAi().canPlaySa(cast) == AiPlayDecision.WillPlay;
        boolean legal=cast.canTarget(target);
        String mode=spell.replace(' ','-')+"-"+hand+"-"+self+"-"+(phase==PhaseType.MAIN1 ? "first":"second");
        System.out.printf("TRACE discard-%s-legal|%b|%b%n",mode,legal,ai);
        if (!legal) return;
        if (!((PlayerControllerAi)p.getController()).playWithRollback(cast, a->{a.resetTargets();a.getTargets().add(target);})) throw new AssertionError(mode);
        System.out.printf("TRACE discard-%s-cast|%d|%d|%d%n",mode,target.getCardsIn(ZoneType.Hand).size(),target.getCardsIn(ZoneType.Graveyard).size(),g.getStack().size());
        t.finishStack(g);
        System.out.printf("TRACE discard-%s-done|%d|%d|%d%n",mode,target.getCardsIn(ZoneType.Hand).size(),target.getCardsIn(ZoneType.Graveyard).size(),g.getStack().size());
    }

    private static void discardOptions(CastingTrace t,String spell,int life,boolean resource) {
        Game g=t.initAndCreateGame();
        Player p=g.getPlayers().get(1),q=g.getPlayers().get(0);
        p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(life,null);
        t.addCards(spell.equals("Skullscorch") ? "Mountain" : "Swamp",4,p);
        for (int i=0;i<3;i++) t.addCardToZone("Plains",q,ZoneType.Hand);
        Card host=t.addCardToZone(spell,p,ZoneType.Hand);
        if (resource && spell.equals("Flay")) t.addCard("Forest",q);
        Card shock=null;
        if (spell.equals("Whispers of Emrakul")) {
            for (String n : List.of("Ornithopter","Swamp","Forest")) t.addCardToZone(n,p,ZoneType.Graveyard);
            shock=t.addCardToZone("Shock",p,ZoneType.Library);
        }
        g.getPhaseHandler().devModeSet(PhaseType.MAIN2,p); t.finishSpyAction(g);
        SpellAbility cast=host.getFirstSpellAbility();
        cast.setActivatingPlayer(p);
        if (!((PlayerControllerAi)p.getController()).playWithRollback(cast,a->{a.resetTargets();a.getTargets().add(q);})) throw new AssertionError(spell);
        if (resource && shock!=null) g.getAction().moveToGraveyard(shock,null);
        t.finishStack(g);
        System.out.printf("TRACE discard-option-%s-%d-%b|%d|%d|%d%n",spell.replace(' ','-'),life,resource,
                q.getCardsIn(ZoneType.Hand).size(),q.getLife(),q.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isTapped).count());
    }

    private static void cycling(CastingTrace t) {
        Game g=t.initAndCreateGame();
        Player p=g.getPlayers().get(1),q=g.getPlayers().get(0);
        p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
        t.addCards("Swamp",6,p); t.addCard("Mountain",p); t.addCard("Island",p);
        Card scream=t.addCardToZone("Resounding Scream",p,ZoneType.Hand);
        t.addCardToZone("Forest",p,ZoneType.Library);
        for (int i=0;i<3;i++) t.addCardToZone("Plains",q,ZoneType.Hand);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN2,p); t.finishSpyAction(g);
        SpellAbility ability=scream.getSpellAbilities().stream().filter(SpellAbility::isCycling).findFirst().orElseThrow();
        ability.setActivatingPlayer(p);
        if (!((PlayerControllerAi)p.getController()).playWithRollback(ability,a->{})) throw new AssertionError("cycle");
        t.finishSpyAction(g);
        for (String stage : List.of("activated","discarded","drawn")) {
            if (!stage.equals("activated")) {g.getStack().resolveStack();t.finishSpyAction(g);}
            System.out.printf("TRACE discard-cycle-%s|%d|%d|%d|%d%n",stage,p.getCardsIn(ZoneType.Hand).size(),q.getCardsIn(ZoneType.Hand).size(),
                    p.getCardsIn(ZoneType.Graveyard).size(),g.getStack().size());
        }
    }

    static void run(CastingTrace t) {
        for (String mode : List.of("coffers","signet","prefloated","basic","sol","high-tide","ancient-tomb","petal","tower")) payment(t,mode);
        Game g=t.initAndCreateGame();
        Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
        Card island=t.addCard("Island",q);
        SpellAbility cast=t.addCardToZone("Bear Cub",p,ZoneType.Hand).getFirstSpellAbility();
        cast.setActivatingPlayer(p);
        cast.getPayingMana().add(new Mana((byte)2,island,null,q));
        new ManaRefundService(cast).refundManaPaid();
        trace("foreign","refund",g,p,q,false);
        for (String name : List.of("Hymn to Tourach","Mind Knives","Stupor","Specter's Wail","Flay","Skullscorch","Resounding Scream","Whispers of Emrakul")) {
            discard(t,name,3,false,PhaseType.MAIN1);
            discard(t,name,3,false,PhaseType.MAIN2);
            discard(t,name,0,false,PhaseType.MAIN2);
            discard(t,name,1,true,PhaseType.MAIN2);
        }
        for (String spell : List.of("Flay","Whispers of Emrakul"))
            for (boolean resource : List.of(false,true)) discardOptions(t,spell,20,resource);
        for (int life : List.of(3,4,7,8,20)) discardOptions(t,"Skullscorch",life,false);
        cycling(t);
    }
}
