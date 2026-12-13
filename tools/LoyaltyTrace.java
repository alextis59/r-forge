package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

final class LoyaltyTrace {
  private static void trace(String mode, String step, Game g, Player p, Player q) {
    List<String> rows = new ArrayList<>();
    for (Player seat : List.of(p, q)) {
      List<String> permanents = new ArrayList<>();
      for (Card c : seat.getCardsIn(ZoneType.Battlefield)) {
        if (c.isPlaneswalker())
          permanents.add(c.getName() + "=" + c.getCounters(CounterEnumType.LOYALTY));
        else if (c.isCreature())
          permanents.add(
              c.getName()
                  + "="
                  + c.getNetPower()
                  + "/"
                  + c.getNetToughness()
                  + "/"
                  + c.getDamage()
                  + "/"
                  + c.hasKeyword(Keyword.TRAMPLE));
        else if (seat == q && c.getName().equals("Island"))
          permanents.add("Island=" + c.isTapped());
      }
      Collections.sort(permanents);
      rows.add(
          seat.getLife()
              + "/"
              + seat.getCardsIn(ZoneType.Hand).size()
              + "/"
              + String.join(",", permanents));
    }
    System.out.println(
        "TRACE loyalty-"
            + mode
            + "-"
            + step
            + "|"
            + g.getStack().size()
            + "|"
            + String.join("|", rows));
  }

  private static void stifle(CastingTrace t, Game g, Player q) {
    t.addCard("Island", q);
    var top = g.getStack().peekAbility();
    if (!t.cast(t.addCardToZone("Stifle", q, ZoneType.Hand), q, sa -> sa.getTargets().add(top)))
      throw new AssertionError("Stifle");
  }

  private static void silverState(String mode, String step, Game g, Player p) {
    var hand = p.getCardsIn(ZoneType.Hand).stream().map(Card::getName).sorted().toList();
    var exile = p.getCardsIn(ZoneType.Exile).stream().map(c -> c.getName() + "/" + c.getCounters(CounterEnumType.SILVER)).sorted().toList();
    var bodies = p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isToken)
        .map(c -> c.getNetPower() + "/" + c.getNetToughness()).sorted().toList();
    System.out.printf("TRACE karn-%s-%s|%d|%d|%s|%s|%s%n", mode, step, g.getStack().size(),
        p.getCardsIn(ZoneType.Library).size(), String.join(",",hand),String.join(",",exile),String.join(",",bodies));
  }

  private static void silver(CastingTrace t) {
    for (String mode : List.of("empty", "single", "pair", "source-leaves", "construct")) {
      Game g = t.initAndCreateGame();
      Player p = g.getPlayers().get(1), other = g.getPlayers().get(0);
      p.setTeam(1); other.setTeam(0);
      g.getPhaseHandler().devModeSet(PhaseType.MAIN2,p);
      Card karn = t.addCard("Karn, Scion of Urza",p);
      karn.setCounters(CounterEnumType.LOYALTY,5);
      Card artifact = t.addCard("Memnite",p);
      if (!mode.equals("empty")) t.addCardToZone("Forest",p,ZoneType.Library);
      if (mode.equals("pair") || mode.equals("source-leaves")) t.addCardToZone("Hill Giant",p,ZoneType.Library);
      t.finishSpyAction(g);
      var api = mode.equals("construct") ? forge.game.ability.ApiType.Token : forge.game.ability.ApiType.Dig;
      var sa = karn.getSpellAbilities().stream().filter(a -> a.getApi()==api).findFirst().orElseThrow();
      sa.setActivatingPlayer(p);
      if (!((PlayerControllerAi)p.getController()).playWithRollback(sa,null)) throw new AssertionError(mode);
      if (mode.equals("source-leaves")) g.getAction().moveToHand(karn,null);
      silverState(mode,"paid",g,p);
      t.finishStack(g);
      silverState(mode,"resolved",g,p);
      if (mode.equals("source-leaves")) {
        Card second = t.addCard("Karn, Scion of Urza",p);
        second.setCounters(CounterEnumType.LOYALTY,5);
        var recover = second.getSpellAbilities().stream().filter(a -> a.getApi()==forge.game.ability.ApiType.ChangeZone).findFirst().orElseThrow();
        recover.setActivatingPlayer(p);
        if (!((PlayerControllerAi)p.getController()).playWithRollback(recover,null)) throw new AssertionError("recover silver");
        t.finishStack(g);
        silverState(mode,"recovered",g,p);
      } else if (mode.equals("construct")) {
        g.getAction().moveToHand(artifact,null);
        t.finishSpyAction(g);
        silverState(mode,"one-artifact",g,p);
      }
    }
  }

  private static void proliferate(CastingTrace t) {
    for (String mode : List.of("walker", "bear", "experience", "energy", "ticket", "poison", "protected", "risky")) {
      Game g = t.initAndCreateGame();
      Player p = g.getPlayers().get(1), other = g.getPlayers().get(0);
      p.setTeam(1); other.setTeam(0);
      g.getPhaseHandler().devModeSet(PhaseType.MAIN2,p);
      Card bastion = t.addCard("Karn's Bastion",p);
      t.addCards("Wastes",4,p);
      Card walker = t.addCard("Karn, Scion of Urza",p);
      walker.setCounters(CounterEnumType.LOYALTY,5);
      Card bear = t.addCard("Runeclaw Bear",p);
      if (mode.equals("bear")) bear.setCounters(CounterEnumType.P1P1,1);
      if (mode.equals("experience") || mode.equals("risky")) p.setCounters(CounterEnumType.EXPERIENCE,2);
      if (mode.equals("risky")) p.setCounters(CounterEnumType.POISON,6);
      if (mode.equals("energy")) p.setCounters(CounterEnumType.ENERGY,1);
      if (mode.equals("ticket")) p.setCounters(CounterEnumType.TICKET,1);
      if (mode.equals("poison") || mode.equals("protected")) other.setCounters(CounterEnumType.POISON,9);
      if (mode.equals("protected")) t.addCard("Solemnity",other);
      t.finishSpyAction(g);
      var sa = bastion.getSpellAbilities().stream().filter(a -> a.getApi()==forge.game.ability.ApiType.Proliferate).findFirst().orElseThrow();
      sa.setActivatingPlayer(p);
      boolean play = SpellApiToAi.Converter.get(sa).canPlayWithSubs(p,sa).willingToPlay();
      if (play) {
        if (!((PlayerControllerAi)p.getController()).playWithRollback(sa,null)) throw new AssertionError(mode+" payment");
        t.finishStack(g);
      }
      System.out.printf("TRACE karn-proliferate-%s|%b|%d/%d/%d/%d/%d/%d/%d%n",mode,play,
          walker.getCounters(CounterEnumType.LOYALTY),bear.getCounters(CounterEnumType.P1P1),
          p.getCounters(CounterEnumType.EXPERIENCE),p.getCounters(CounterEnumType.ENERGY),p.getCounters(CounterEnumType.TICKET),
          p.getCounters(CounterEnumType.POISON),other.getCounters(CounterEnumType.POISON));
    }
  }

  static void run(CastingTrace t) {
    torch(t);
    silver(t);
    proliferate(t);
    for (String mode :
        List.of(
            "untap",
            "partial",
            "beast",
            "overrun",
            "plus",
            "x",
            "last",
            "ultimate",
            "walker",
            "stifle",
            "wheel",
            "sweep",
            "tokens",
            "keep-tokens")) {
      Game g = t.initAndCreateGame();
      Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
      p.setTeam(1);
      q.setTeam(0);
      p.setLife(20, null);
      q.setLife(20, null);
      String name =
          switch (mode) {
            case "untap", "partial", "beast", "overrun" -> "Garruk Wildspeaker";
            case "wheel", "sweep", "tokens", "keep-tokens" -> "Chandra, Flamecaller";
            default -> "Chandra Nalaar";
          };
      t.addCards("Forest", 4, p);
      t.addCards("Mountain", 4, p);
      if (List.of("overrun", "ultimate", "keep-tokens").contains(mode))
        t.addCard("Doubling Season", p);
      t.addCard("Grizzly Bears", p);
      Card islandA = t.addCard("Island", q), islandB = t.addCard("Island", q);
      islandA.setTapped(true);
      islandB.setTapped(true);
      Card giant = t.addCard("Hill Giant", q);
      for (int i = 0; i < 9; i++)
        for (Player seat : List.of(p, q)) t.addCardToZone("Forest", seat, ZoneType.Library);
      if (mode.equals("wheel")) {
        t.addCardToZone("Island", p, ZoneType.Hand);
        t.addCardToZone("Swamp", p, ZoneType.Hand);
      }
      g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
      t.finishSpyAction(g);
      Card spell = t.addCardToZone(name, p, ZoneType.Hand);
      if (!t.cast(spell, p, null)) throw new AssertionError(mode + " cast");
      t.finishStack(g);
      Card walker = g.getCardState(spell, null);
      Card opposing = mode.equals("walker") ? t.addCard("Garruk Wildspeaker", q) : null;
      if (opposing != null)
        opposing.addCounterInternal(CounterEnumType.LOYALTY, 3, q, false, null, null);
      trace(mode, "entered", g, p, q);
      int i =
          switch (mode) {
            case "beast", "x", "last", "stifle", "wheel" -> 1;
            case "overrun", "ultimate", "sweep" -> 2;
            default -> 0;
          };
      var abilities =
          walker.getSpellAbilities().stream()
              .filter(sa -> sa.isActivatedAbility() && sa.hasParam("Planeswalker"))
              .toList();
      SpellAbility a = abilities.get(i);
      a.setActivatingPlayer(p);
      int x =
          switch (mode) {
            case "last" -> 6;
            case "sweep", "x", "stifle" -> 3;
            default -> 0;
          };
      a.setXManaCostPaid(x);
      if (!((PlayerControllerAi) p.getController())
          .playWithRollback(
              a,
              sa -> {
                sa.setXManaCostPaid(x);
                switch (mode) {
                  case "untap", "partial" -> {
                    sa.getTargets().add(islandA);
                    sa.getTargets().add(islandB);
                  }
                  case "x", "last", "stifle" -> sa.getTargets().add(giant);
                  case "walker" -> sa.getTargets().add(opposing);
                  case "plus", "ultimate" -> sa.getTargets().add(q);
                  default -> {}
                }
              })) throw new AssertionError(mode + " cost");
      t.finishSpyAction(g);
      trace(mode, "paid", g, p, q);
      if (mode.equals("partial")) {
        g.getAction().moveToHand(islandA, null);
        t.finishSpyAction(g);
      }
      if (mode.equals("stifle")) stifle(t, g, q);
      t.finishStack(g);
      trace(mode, "resolved", g, p, q);
      if (mode.equals("tokens") || mode.equals("keep-tokens")) {
        g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
        if (!g.getPhaseHandler().devAdvanceToPhase(PhaseType.END_OF_TURN, () -> t.finishStack(g)))
          throw new AssertionError(mode);
        t.finishSpyAction(g);
        trace(mode, "end", g, p, q);
        if (mode.equals("keep-tokens")) stifle(t, g, q);
        t.finishStack(g);
        trace(mode, "finished", g, p, q);
      }
    }
  }

  private static void torchState(String mode, String step, Game g, Player p, Player q) {
    var mine = p.getCardsIn(ZoneType.Battlefield);
    int loyalty = mine.stream().filter(Card::isPlaneswalker)
        .mapToInt(c -> c.getCounters(CounterEnumType.LOYALTY)).findFirst().orElse(-1);
    System.out.printf("TRACE torch-%s-%s|%d|%d|%d|%d|%d|%d|%d|%d|%d%n",
        mode, step, g.getStack().size(), q.getLife(), p.getManaPool().getAmountOfColor((byte)8),
        p.getCardsIn(ZoneType.Exile).size(), p.getCardsIn(ZoneType.Library).size(), loyalty,
        mine.stream().filter(Card::isCreature).count(),
        q.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isCreature).count(),
        p.getCardsIn(ZoneType.Command).stream().filter(Card::isEmblem).count());
  }

  private static void torch(CastingTrace t) {
    for (String mode : List.of("empty","land","expensive","paid","source-leaves","mana","stifle","removal","emblem")) {
      Game g = t.initAndCreateGame();
      Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
      p.setTeam(1); q.setTeam(0);
      p.setLife(20,null); q.setLife(20,null);
      g.getPhaseHandler().devModeSet(PhaseType.MAIN2,p);
      Card walker = t.addCard("Chandra, Torch of Defiance",p);
      walker.setCounters(CounterEnumType.LOYALTY,mode.equals("emblem") ? 7 : 4);
      if (mode.equals("paid")) t.addCards("Forest",2,p);
      if (mode.equals("paid") || mode.equals("expensive"))
        t.addCardToZone("Grizzly Bears",p,ZoneType.Library);
      if (mode.equals("land") || mode.equals("source-leaves"))
        t.addCardToZone("Forest",p,ZoneType.Library);
      Card giant = mode.equals("removal") ? t.addCard("Hill Giant",q) : null;
      t.finishSpyAction(g);
      int idx = switch (mode) {
        case "mana", "stifle" -> 1;
        case "removal" -> 2;
        case "emblem" -> 3;
        default -> 0;
      };
      SpellAbility a = walker.getSpellAbilities().stream().filter(sa -> sa.isPwAbility()).toList().get(idx);
      a.setActivatingPlayer(p);
      if (!((PlayerControllerAi)p.getController()).playWithRollback(a,sa -> {
        if (giant != null) sa.getTargets().add(giant);
      })) throw new AssertionError("torch "+mode);
      t.finishSpyAction(g);
      torchState(mode,"paid",g,p,q);
      if (mode.equals("source-leaves")) g.getAction().moveToHand(walker,null);
      if (mode.equals("stifle")) stifle(t,g,q);
      g.getStack().resolveStack(); t.finishSpyAction(g);
      torchState(mode,"first",g,p,q);
      if (mode.equals("emblem")) {
        if (!t.cast(t.addCardToZone("Memnite",p,ZoneType.Hand),p,null)) throw new AssertionError("Memnite");
        t.finishSpyAction(g);
        torchState(mode,"cast",g,p,q);
      }
      t.finishStack(g);
      torchState(mode,"finished",g,p,q);
    }
  }

  static void combat(CastingTrace t) {
    for (String mode :
        List.of("mixed", "blocked", "trample", "vanished", "first-strike", "bolt", "tax")) {
      Game g = t.initAndCreateGame();
      Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
      p.setTeam(1);
      q.setTeam(0);
      p.setLife(20, null);
      q.setLife(20, null);
      Card a =
          t.addCard(
              switch (mode) {
                case "trample" -> "Colossal Dreadmaw";
                case "first-strike" -> "Fencing Ace";
                default -> "Hill Giant";
              },
              p);
      Card b = t.addCard("Grizzly Bears", p);
      Card walker = t.addCard("Garruk Wildspeaker", q);
      walker.addCounterInternal(
          CounterEnumType.LOYALTY, mode.equals("first-strike") ? 1 : 3, q, false, null, null);
      if (mode.equals("tax")) t.addCard("Ghostly Prison", q);
      Card blocker = t.addCard("Grizzly Bears", q);
      g.getPhaseHandler().devModeSet(PhaseType.COMBAT_DECLARE_ATTACKERS, p);
      var combat = new forge.game.combat.Combat(p);
      g.getPhaseHandler().setCombat(combat);
      combat.addAttacker(a, walker);
      a.setTapped(true);
      if (mode.equals("mixed")) {
        combat.addAttacker(b, q);
        b.setTapped(true);
      }
      trace(mode, "attacking", g, p, q);
      g.getPhaseHandler().devModeSet(PhaseType.COMBAT_DECLARE_BLOCKERS, p, false);
      boolean blocks = mode.equals("blocked") || mode.equals("trample");
      if (blocks) combat.addBlocker(a, blocker);
      combat.setBlocked(a, blocks);
      if (mode.equals("mixed")) combat.setBlocked(b, false);
      combat.orderBlockersForDamageAssignment();
      combat.orderAttackersForDamageAssignment();
      t.finishSpyAction(g);
      if (mode.equals("vanished")) {
        g.getAction().moveToHand(walker, null);
        t.finishSpyAction(g);
      }
      if (mode.equals("bolt")) {
        t.addCard("Mountain", p);
        if (!t.cast(
            t.addCardToZone("Lightning Bolt", p, ZoneType.Hand),
            p,
            sa -> sa.getTargets().add(walker))) throw new AssertionError(mode);
        t.finishStack(g);
      }
      if (mode.equals("first-strike")) {
        g.getPhaseHandler().devModeSet(PhaseType.COMBAT_FIRST_STRIKE_DAMAGE, p, false);
        combat.assignCombatDamage(true);
        combat.dealAssignedDamage();
        t.finishSpyAction(g);
        trace(mode, "first", g, p, q);
      }
      g.getPhaseHandler().devModeSet(PhaseType.COMBAT_DAMAGE, p, false);
      combat.assignCombatDamage(false);
      combat.dealAssignedDamage();
      t.finishSpyAction(g);
      trace(mode, "damage", g, p, q);
    }
  }

  private static void tribalState(String mode, String step, Game g, Player p, Player q) {
    trace(mode, step, g, p, q);
    List<String> traits = new ArrayList<>();
    for (Card c : p.getCreaturesInPlay())
      traits.add(
          c.getName()
              + "="
              + c.getCounters(CounterEnumType.P1P1)
              + "/"
              + c.hasKeyword(Keyword.DEATHTOUCH)
              + "/"
              + c.hasKeyword(Keyword.LIFELINK));
    Collections.sort(traits);
    System.out.println(
        "TRACE loyalty-" + mode + "-" + step + "-traits|" + String.join(",", traits));
  }

  static void tribal(CastingTrace t) {
    for (String mode :
        List.of(
            "pump-vamp",
            "pump-bear",
            "pump-grow",
            "pump-bounce",
            "deploy",
            "no-sac",
            "drain",
            "stifle-drain")) {
      Game g = t.initAndCreateGame();
      Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
      p.setTeam(1);
      q.setTeam(0);
      p.setLife(20, null);
      q.setLife(List.of("drain", "stifle-drain").contains(mode) ? 3 : 20, null);
      t.addCards("Swamp", 3, p);
      t.addCard("Island", q);
      if (mode.equals("pump-grow")) t.addCard("Doubling Season", p);
      Card victim =
          List.of("no-sac", "deploy").contains(mode)
              ? null
              : t.addCard(mode.equals("pump-bear") ? "Grizzly Bears" : "Barony Vampire", p);
      if (mode.equals("deploy")) t.addCardToZone("Vampire Nighthawk", p, ZoneType.Hand);
      g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
      t.finishSpyAction(g);
      Card spell = t.addCardToZone("Sorin, Imperious Bloodlord", p, ZoneType.Hand);
      if (!t.cast(spell, p, null)) throw new AssertionError(mode + " cast");
      t.finishStack(g);
      Card sorin = g.getCardState(spell, null);
      var abilities =
          sorin.getSpellAbilities().stream()
              .filter(a -> a.isActivatedAbility() && a.hasParam("Planeswalker"))
              .toList();
      var a = abilities.get(mode.startsWith("pump") ? 0 : mode.equals("deploy") ? 2 : 1);
      a.setActivatingPlayer(p);
      tribalState(mode, "entered", g, p, q);
      if (!((PlayerControllerAi) p.getController())
          .playWithRollback(
              a,
              sa -> {
                if (mode.startsWith("pump")) sa.getTargets().add(victim);
              })) throw new AssertionError(mode + " payment");
      t.finishSpyAction(g);
      tribalState(mode, "paid", g, p, q);
      if (mode.equals("pump-bounce")) {
        g.getAction().moveToHand(victim, null);
        t.finishSpyAction(g);
      }
      g.getStack().resolveStack();
      t.finishSpyAction(g);
      tribalState(mode, "effect", g, p, q);
      if (mode.equals("stifle-drain")) {
        var top = g.getStack().peekAbility();
        if (top == null
            || !t.cast(
                t.addCardToZone("Stifle", q, ZoneType.Hand), q, sa -> sa.getTargets().add(top)))
          throw new AssertionError(mode + " reflexive trigger");
      }
      t.finishStack(g);
      tribalState(mode, "done", g, p, q);
    }
  }

  static long benchmark(CastingTrace t) {
    Game g = t.initAndCreateGame();
    Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
    p.setTeam(1);
    q.setTeam(0);
    p.setLife(20, null);
    q.setLife(20, null);
    g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
    Card chandra = t.addCard("Chandra Nalaar", p);
    chandra.addCounterInternal(CounterEnumType.LOYALTY, 6, p, false, null, null);
    Card giant = t.addCard("Hill Giant", q), bears = t.addCard("Grizzly Bears", q);
    t.finishSpyAction(g);
    var ability =
        chandra.getSpellAbilities().stream()
            .filter(a -> "SubCounter<X/LOYALTY>".equals(a.getParam("Cost")))
            .findFirst()
            .orElseThrow();
    ability.setActivatingPlayer(p);
    long start = System.nanoTime();
    var plan = forge.ai.simulation.XChoice.loyaltyPlan(p, ability);
    if (plan == null
        || !((PlayerControllerAi) p.getController())
            .playWithRollback(
                ability,
                a -> {
                  a.setXManaCostPaid(plan.x);
                  a.getTargets().add(plan.target);
                })) throw new AssertionError("Chandra activation");
    t.finishStack(g);
    long elapsed = System.nanoTime() - start;
    if (plan.x != 3
        || plan.target != giant
        || chandra.getCounters(CounterEnumType.LOYALTY) != 3
        || !giant.isInZone(ZoneType.Graveyard)
        || !bears.isInZone(ZoneType.Battlefield)
        || q.getCreaturesInPlay().size() != 1
        || !g.getStack().isEmpty()) throw new AssertionError("Chandra end state");
    return elapsed;
  }
}
