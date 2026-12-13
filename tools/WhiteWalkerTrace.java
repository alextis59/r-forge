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

final class WhiteWalkerTrace {
  private static void state(String mode, String step, Game g, Player p, Player q) {
    List<String> fields = new ArrayList<>();
    for (Player seat : List.of(p, q)) {
      List<String> board = new ArrayList<>(), command = new ArrayList<>();
      for (Card c : seat.getCardsIn(ZoneType.Battlefield)) {
        if (List.of("Plains", "Island", "Mountain").contains(c.getName())) continue;
        String stats = c.isCreature() ? c.getNetPower() + "/" + c.getNetToughness() : "-";
        board.add(
            c.getName()
                + "="
                + stats
                + "/"
                + c.getCounters(CounterEnumType.LOYALTY)
                + "/"
                + c.getDamage()
                + "/"
                + c.hasKeyword(Keyword.FLYING)
                + "/"
                + c.getAmountOfKeyword(Keyword.INDESTRUCTIBLE)
                + "/"
                + c.isPlaneswalker()
                + "/"
                + c.getType().hasSubtype("Ally")
                + "/"
                + c.getAmountOfKeyword(Keyword.LIFELINK));
      }
      for (Card c : seat.getCardsIn(ZoneType.Command)) {
        if (c.isEmblem()) command.add(c.getName());
        else if (c.getEffectSource() != null
            && c.getEffectSource().getName().equals("Gideon, Ally of Zendikar"))
          command.add("shield");
      }
      Collections.sort(board);
      Collections.sort(command);
      fields.add(String.join(",", board) + ";" + String.join(",", command));
    }
    System.out.println(
        "TRACE white-walker-"
            + mode
            + "-"
            + step
            + "|"
            + g.getStack().size()
            + "|"
            + String.join("|", fields));
  }

  private static void activate(
      Game g, CastingTrace t, Player p, Card source, int index, Card target) {
    var abilities =
        source.getSpellAbilities().stream()
            .filter(a -> a.isActivatedAbility() && a.hasParam("Planeswalker"))
            .toList();
    var ability = abilities.get(index);
    ability.setActivatingPlayer(p);
    if (!((PlayerControllerAi) p.getController())
        .playWithRollback(
            ability,
            sa -> {
              if (target != null) sa.getTargets().add(target);
            })) throw new AssertionError("loyalty payment for " + source);
    t.finishSpyAction(g);
  }

  private static Card castWalker(CastingTrace t, Game g, Player p, String name) {
    Card c = t.addCardToZone(name, p, ZoneType.Hand);
    if (!t.cast(c, p, null)) throw new AssertionError("cast " + name);
    t.finishStack(g);
    return g.getCardState(c, null);
  }

  static void run(CastingTrace t) {
    for (String mode :
        List.of(
            "soldier",
            "knight",
            "pump-own",
            "pump-enemy",
            "pump-blink",
            "elspeth-emblem",
            "counter-emblem",
            "gideon-emblem",
            "two-emblems",
            "two-elspeth-emblems",
            "animate",
            "shock",
            "wither",
            "banefire",
            "blink-before",
            "blink-after")) {
      Game g = t.initAndCreateGame();
      Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
      p.setTeam(1);
      q.setTeam(0);
      for (Player seat : List.of(p, q)) {
        seat.setLife(20, null);
        for (int i = 0; i < 6; i++) t.addCardToZone("Plains", seat, ZoneType.Library);
      }
      boolean elspeth =
          List.of(
                  "soldier",
                  "pump-own",
                  "pump-enemy",
                  "pump-blink",
                  "elspeth-emblem",
                  "counter-emblem",
                  "two-elspeth-emblems")
              .contains(mode);
      String name = elspeth ? "Elspeth, Knight-Errant" : "Gideon, Ally of Zendikar";
      t.addCards("Plains", 4, p);
      t.addCard("Forest", p);
      t.addCard("Sol Ring", p);
      Card bear = t.addCard("Grizzly Bears", p), giant = t.addCard("Hill Giant", q);
      t.addCard("Mountain", q);
      t.addCard("Island", q);
      if (List.of("elspeth-emblem", "counter-emblem", "two-elspeth-emblems").contains(mode))
        t.addCard("Doubling Season", p);
      if (mode.equals("wither")) t.addCard("Everlasting Torment", q);
      g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
      t.finishSpyAction(g);
      Card walker = castWalker(t, g, p, name);
      state(mode, "entered", g, p, q);
      int i =
          mode.contains("emblem") ? 2 : mode.equals("knight") || mode.startsWith("pump") ? 1 : 0;
      activate(
          g,
          t,
          p,
          walker,
          i,
          mode.startsWith("pump") ? mode.equals("pump-own") ? bear : giant : null);
      state(mode, "paid", g, p, q);
      if (mode.equals("counter-emblem")) {
        var top = g.getStack().peekAbility();
        if (!t.cast(t.addCardToZone("Stifle", q, ZoneType.Hand), q, sa -> sa.getTargets().add(top)))
          throw new AssertionError(mode);
      }
      if (mode.equals("blink-before") || mode.equals("pump-blink")) {
        Card target = mode.equals("blink-before") ? walker : giant;
        Card inHand = g.getAction().moveToHand(target, null);
        g.getAction().moveToPlay(inHand, inHand.getOwner(), null, null);
        t.finishSpyAction(g);
      }
      t.finishStack(g);
      state(mode, "resolved", g, p, q);
      if (mode.equals("shock") || mode.equals("wither")) {
        if (!t.cast(
            t.addCardToZone("Shock", q, ZoneType.Hand), q, sa -> sa.getTargets().add(walker)))
          throw new AssertionError(mode);
        t.finishStack(g);
      }
      if (mode.equals("banefire")) {
        t.addCards("Mountain", 6, p);
        SpellAbility sa = t.addCardToZone("Banefire", p, ZoneType.Hand).getFirstSpellAbility();
        sa.setActivatingPlayer(p);
        sa.setXManaCostPaid(5);
        if (!((PlayerControllerAi) p.getController())
            .playWithRollback(
                sa,
                s -> {
                  s.setXManaCostPaid(5);
                  s.getTargets().add(walker);
                })) throw new AssertionError(mode);
        t.finishStack(g);
      }
      if (mode.equals("blink-after")) {
        g.getAction().moveToHand(walker, null);
        t.finishSpyAction(g);
      }
      if (mode.contains("emblem")) {
        if (List.of("two-emblems", "two-elspeth-emblems").contains(mode)) {
          t.addCards("Plains", 4, p);
          Card second = castWalker(t, g, p, name);
          activate(g, t, p, second, 2, null);
          t.finishStack(g);
        }
        t.addCard("Hill Giant", p);
        g.getAction()
            .moveToPlay(t.addCardToZone("Chandra Nalaar", p, ZoneType.Hand), p, null, null);
        t.finishSpyAction(g);
      }
      state(mode, "later", g, p, q);
      g.getEndOfTurn().executeUntil();
      g.getCleanup().executeUntil();
      t.finishSpyAction(g);
      state(mode, "cleaned", g, p, q);
    }
    visitor(t);
    pacifism(t);
  }

  private static void visitor(CastingTrace t) {
    final String name = "Sorin, Solemn Visitor";
    for (String mode :
        List.of(
            "visitor-plus",
            "visitor-counter-plus",
            "visitor-vampire",
            "visitor-upkeep",
            "visitor-counter-upkeep",
            "visitor-empty",
            "visitor-twice")) {
      Game g = t.initAndCreateGame();
      Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
      p.setTeam(1);
      q.setTeam(0);
      for (Player seat : List.of(p, q)) {
        seat.setLife(20, null);
        for (int i = 0; i < 8; i++) t.addCardToZone("Plains", seat, ZoneType.Library);
      }
      boolean emblem =
          List.of("visitor-upkeep", "visitor-counter-upkeep", "visitor-empty", "visitor-twice")
              .contains(mode);
      for (String n :
          List.of("Plains", "Plains", "Swamp", "Swamp", "Grizzly Bears", "Vampire Nighthawk"))
        t.addCard(n, p);
      if (emblem) t.addCard("Doubling Season", p);
      t.addCard("Island", q);
      if (!mode.equals("visitor-empty")) t.addCard("Hill Giant", q);
      g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
      t.finishSpyAction(g);
      Card host = castWalker(t, g, p, name);
      activate(g, t, p, host, emblem ? 2 : mode.equals("visitor-vampire") ? 1 : 0, null);
      state(mode, "paid", g, p, q);
      if (mode.equals("visitor-counter-plus")) counter(t, g, q);
      t.finishStack(g);
      state(mode, "resolved", g, p, q);
      Card returned = g.getAction().moveToHand(host, null);
      t.addCard("Runeclaw Bear", p);
      if (mode.equals("visitor-twice")) {
        Card second = g.getAction().moveToPlay(returned, p, null, null);
        t.finishSpyAction(g);
        activate(g, t, p, second, 2, null);
        t.finishStack(g);
        t.addCard("Grizzly Bears", q);
      }
      t.finishSpyAction(g);
      state(mode, "later", g, p, q);
      for (String label : List.of("opp", "own", "again")) {
        var phases = g.getPhaseHandler();
        phases.devModeSet(PhaseType.MAIN2, phases.getPlayerTurn(), phases.getTurn());
        if (!phases.devAdvanceThroughTurnEnd(PhaseType.UPKEEP, () -> t.finishStack(g)))
          throw new AssertionError(mode + " " + label);
        t.finishSpyAction(g);
        state(mode, label, g, p, q);
        if (label.equals("opp") && mode.equals("visitor-counter-upkeep")) counter(t, g, q);
        t.finishStack(g);
        state(mode, label + "-resolved", g, p, q);
      }
    }
  }

  private static void counter(CastingTrace t, Game g, Player q) {
    var top = g.getStack().peekAbility();
    if (top == null
        || !t.cast(t.addCardToZone("Stifle", q, ZoneType.Hand), q, sa -> sa.getTargets().add(top)))
      throw new AssertionError("counter Sorin ability");
  }

  private static void pacifism(CastingTrace t) {
    Game g = t.initAndCreateGame();
    Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
    t.addCards("Plains", 2, p);
    Card bear = t.addCard("Grizzly Bears", p), giant = t.addCard("Hill Giant", q);
    bear.setSickness(false);
    giant.setSickness(false);
    g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
    for (String step : List.of("before", "attached", "removed")) {
      if (step.equals("attached")) {
        if (!t.cast(
            t.addCardToZone("Pacifism", p, ZoneType.Hand), p, sa -> sa.getTargets().add(giant)))
          throw new AssertionError(step);
        t.finishStack(g);
      } else if (step.equals("removed")) {
        Card aura =
            p.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.getName().equals("Pacifism"))
                .findFirst()
                .orElseThrow();
        g.getAction().moveToHand(aura, null);
        t.finishSpyAction(g);
      }
      boolean attack = forge.game.combat.CombatUtil.canAttack(giant, p);
      boolean block = forge.game.combat.CombatUtil.canBlock(bear, giant);
      System.out.println("TRACE white-pacifism-" + step + "|" + attack + "/" + block);
    }
  }
}
