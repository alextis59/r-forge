package forge.ai;

import forge.game.Game;
import forge.game.ability.AbilityKey;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.trigger.TriggerType;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.stream.Collectors;

final class DonateTrace {
    private static final String GIFT = "Illusions of Grandeur";
    static long benchmark(CastingTrace t) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(30,null);
        t.fillLibrary(p,12); t.fillLibrary(q,12); t.addCards("Island",12,p);
        Card loan = t.addCardToZone(GIFT,p,ZoneType.Hand);
        Card donate = t.addCardToZone("Donate",p,ZoneType.Hand);
        Card repeal = t.addCardToZone("Repeal",p,ZoneType.Hand);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p); t.finishSpyAction(g);
        long start = System.nanoTime();
        if (!t.cast(loan,p,null)) throw new AssertionError("casting Illusions");
        t.finishStack(g);
        Card gift = p.getCardsIn(ZoneType.Battlefield).stream().filter(c->c.getName().equals(GIFT)).findFirst().orElseThrow();
        if (!t.cast(donate,p,sa->{sa.getTargets().add(q);sa.getSubAbility().getTargets().add(gift);})) throw new AssertionError("giving Illusions");
        t.finishStack(g);
        if (!t.cast(repeal,p,sa->{sa.setXManaCostPaid(4);sa.getTargets().add(gift);})) throw new AssertionError("returning Illusions");
        t.finishStack(g);
        long duration = System.nanoTime()-start;
        if (p.getLife()!=40 || q.getLife()!=10 || !g.getStack().isEmpty() || p.getCardsIn(ZoneType.Library).size()!=11 ||
                !zone(p,ZoneType.Hand).equals("Illusions of Grandeur,Runeclaw Bear") || !zone(p,ZoneType.Graveyard).equals("Donate,Repeal") ||
                p.getLandsInPlay().stream().filter(Card::isTapped).count()!=12) throw new AssertionError("Donate benchmark result");
        return duration;
    }
    private static String zone(Player p, ZoneType z) {
        return p.getCardsIn(z).stream().map(Card::getName).sorted().collect(Collectors.joining(","));
    }
    private static void trace(String mode, String step, Game g, Player p, Player q) {
        String gift = "gone";
        for (Player side : List.of(p,q)) for (Card c : side.getCardsIn(ZoneType.Battlefield)) {
            if (c.getName().equals(GIFT)) gift = (side == p ? "caster" : "opponent")+"/"+(c.getOwner()==p)+"/"+c.getCounters(CounterEnumType.AGE);
        }
        System.out.printf("TRACE donate-%s-%s|%d|%d,%d|%s|%s|%s|%s|%s%n",mode,step,g.getStack().size(),
            p.getLife(),q.getLife(),gift,zone(p,ZoneType.Hand),zone(q,ZoneType.Hand),zone(p,ZoneType.Graveyard),zone(q,ZoneType.Graveyard));
    }
    static void run(CastingTrace t) {
        for (String shield : List.of("lethal","nonlethal","Platinum Angel","Platinum Emperion")) {
            Game g = t.initAndCreateGame();
            Player caster = g.getPlayers().get(1), recipient = g.getPlayers().get(0);
            caster.setTeam(1);recipient.setTeam(0); caster.setLife(20,null); recipient.setLife(shield.equals("nonlethal")?21:20,null);
            Card gift = t.createCard(GIFT,caster);
            gift.setGameTimestamp(g.getNextTimestamp()); gift.setController(recipient,g.getNextTimestamp());
            recipient.getZone(ZoneType.Battlefield).add(gift);
            if (shield.startsWith("Platinum")) t.addCard(shield,recipient);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,caster);t.finishSpyAction(g);
            System.out.printf("TRACE donate-rank-%s|%d%n",shield,forge.ai.simulation.AntiCombo.rank(caster,gift));
        }
        Game channel = t.initAndCreateGame();
        Player mana = channel.getPlayers().get(1);
        mana.setLife(20,null); channel.getPlayers().get(0).setLife(20,null);
        t.addCards("Forest",2,mana); t.addCard("Island",mana);
        channel.getPhaseHandler().devModeSet(PhaseType.MAIN1,mana);
        if (!t.cast(t.addCardToZone("Channel",mana,ZoneType.Hand),mana,null)) throw new AssertionError("Channel");
        t.finishStack(channel);
        var ability = mana.getCardsIn(ZoneType.Command).stream().flatMap(c->c.getManaAbilities().stream()).findFirst().orElseThrow();
        ability.setActivatingPlayer(mana);
        if (!((PlayerControllerAi)mana.getController()).playWithRollback(ability,unused->{})) throw new AssertionError("Channel mana");
        System.out.printf("TRACE donate-channel-activate|%d|%d|%d%n",mana.getLife(),mana.getManaPool().getAmountOfColor((byte)32),channel.getStack().size());
        if (!t.cast(t.addCardToZone("Sapphire Medallion",mana,ZoneType.Hand),mana,null)) throw new AssertionError("spend Channel mana");
        t.finishStack(channel);
        System.out.printf("TRACE donate-channel-spent|%d|%d|%d%n",mana.getLife(),mana.getManaPool().totalMana(),mana.getCardsIn(ZoneType.Battlefield).size());
        Game pending = t.initAndCreateGame();
        Player old = pending.getPlayers().get(1), next = pending.getPlayers().get(0);
        old.setTeam(1); next.setTeam(0); old.setLife(20,null); next.setLife(20,null);
        Card host = t.addCard("Illusionary Forces",old);
        t.addCards("Mountain",5,next);
        pending.getPhaseHandler().devModeSet(PhaseType.UPKEEP,old,3);
        pending.getTriggerHandler().resetActiveTriggers();
        pending.getTriggerHandler().runTrigger(TriggerType.Phase,AbilityKey.mapFromPlayer(old),false);
        t.finishSpyAction(pending);
        if (!t.cast(t.addCardToZone("Turn Against",next,ZoneType.Hand),next,sa -> sa.getTargets().add(host)))
            throw new AssertionError("changing control during cumulative upkeep");
        pending.getStack().resolveStack(); t.finishSpyAction(pending);
        System.out.printf("TRACE donate-pending-moved|%d|%b|%d%n",pending.getStack().size(),host.getController()==next,host.getCounters(CounterEnumType.AGE));
        t.finishStack(pending);
        System.out.printf("TRACE donate-pending-paid|%d|%b|%d%n",pending.getStack().size(),host.isInPlay() && host.getController()==next,host.getCounters(CounterEnumType.AGE));
        for (String mode : List.of("upkeep", "self", "removed", "countered", "repeal", "chain")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(30,null);
            t.fillLibrary(p,12); t.fillLibrary(q,12); t.addCards("Island",12,p);
            Card loan = t.addCardToZone(GIFT,p,ZoneType.Hand);
            Card donate = t.addCardToZone("Donate",p,ZoneType.Hand);
            if (mode.equals("countered")) t.addCards("Island",2,q);
            if (mode.equals("removed")) t.addCards("Plains",2,q);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            if (!t.cast(loan,p,null)) throw new AssertionError("casting Illusions");
            g.getStack().resolveStack(); t.finishSpyAction(g); trace(mode,"entered",g,p,q);
            t.finishStack(g); trace(mode,"life",g,p,q);
            Card gift = p.getCardsIn(ZoneType.Battlefield).stream().filter(c->c.getName().equals(GIFT)).findFirst().orElseThrow();
            if (!t.cast(donate,p,sa -> {sa.getTargets().add(mode.equals("self") ? p : q); sa.getSubAbility().getTargets().add(gift);})) throw new AssertionError("Donate "+mode);
            t.finishSpyAction(g); trace(mode,"announced",g,p,q);
            if (mode.equals("removed") && !t.cast(t.addCardToZone("Disenchant",q,ZoneType.Hand),q,sa -> sa.getTargets().add(gift))) throw new AssertionError("destroy gift");
            if (mode.equals("countered")) {
                var target = g.getStack().peekAbility();
                if (!t.cast(t.addCardToZone("Counterspell",q,ZoneType.Hand),q,sa -> sa.getTargets().add(target))) throw new AssertionError("countering Donate");
            }
            t.finishStack(g); trace(mode,"gift",g,p,q);
            if (mode.equals("upkeep")) {
                g.getPhaseHandler().devModeSet(PhaseType.UPKEEP,q);
                g.getTriggerHandler().resetActiveTriggers();
                g.getTriggerHandler().runTrigger(TriggerType.Phase,AbilityKey.mapFromPlayer(q),false);
                t.finishSpyAction(g); trace(mode,"upkeep",g,p,q);
                g.getStack().resolveStack(); t.finishSpyAction(g); trace(mode,"left",g,p,q);
            } else if (mode.equals("repeal") || mode.equals("chain")) {
                boolean exact = mode.equals("repeal");
                Card bounce = t.addCardToZone(exact ? "Repeal" : "Chain of Vapor",p,ZoneType.Hand);
                if (!t.cast(bounce,p,sa->{if (exact) sa.setXManaCostPaid(4); sa.getTargets().add(gift);})) throw new AssertionError("bouncing gift");
                g.getStack().resolveStack(); t.finishSpyAction(g); trace(mode,"left",g,p,q);
            }
            t.finishStack(g); trace(mode,"done",g,p,q);
        }
    }
}
