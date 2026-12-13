package forge.ai;

import forge.ai.simulation.ActivationGuard;
import forge.game.Game;
import forge.game.card.Card;
import forge.game.card.CounterType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.ArrayList;
import java.util.List;

final class ActivationTrace {
  static String board(Player player) {
    List<String> entries = new ArrayList<>();
    for (Card c : player.getCardsIn(ZoneType.Battlefield)) {
      String state = c.getName() + "/" + c.isTapped();
      if (c.isCreature()) {
        state +=
            "/"
                + c.getNetPower()
                + "/"
                + c.getNetToughness()
                + "/"
                + c.getDamage()
                + "/"
                + c.getCounters(CounterType.getType("P1P1"))
                + "/"
                + c.getCounters(CounterType.getType("M1M1"));
      }
      if (c.isCreature()) state += "/" + c.hasKeyword(forge.game.keyword.Keyword.FLYING);
      if (c.isCreature())
        state +=
            "/"
                + c.hasKeyword(forge.game.keyword.Keyword.VIGILANCE)
                + "/"
                + c.hasKeyword(forge.game.keyword.Keyword.DOUBLE_STRIKE);
      if (c.isPlaneswalker()) state += "/" + c.getCounters(CounterType.getType("LOYALTY"));
      entries.add(state);
    }
    entries.sort(String::compareTo);
    return String.join(",", entries);
  }

  private static void trace(String mode, String step, Game g, Player p, Player q) {
    System.out.println(
        "TRACE activation-"
            + mode
            + "-"
            + step
            + "|"
            + p.getLife()
            + "|"
            + board(p)
            + "|"
            + board(q)
            + "|"
            + g.getStack().size());
  }

  static void ajani(CastingTrace t) {
    for (String mode : List.of("optional", "counter", "flight", "cats", "life", "team", "avatar")) {
      Game g = t.initAndCreateGame();
      Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
      p.setTeam(1);
      q.setTeam(0);
      p.setLife(7, null);
      q.setLife(20, null);
      g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
      boolean gold = List.of("life", "team", "avatar").contains(mode);
      Card host = t.addCard(gold ? "Ajani Goldmane" : "Ajani, Caller of the Pride", p);
      host.addCounterInternal(CounterType.getType("LOYALTY"), 9, p, false, null, null);
      Card bear = mode.equals("optional") ? null : t.addCard("Grizzly Bears", p);
      if (mode.equals("team")) {
        t.addCard("Runeclaw Bear", p);
        t.addCard("Runeclaw Bear", q);
      }
      t.finishSpyAction(g);
      int index =
          switch (mode) {
            case "flight", "team" -> 1;
            case "cats", "avatar" -> 2;
            default -> 0;
          };
      var sa =
          host.getSpellAbilities().stream()
              .filter(SpellAbility::isPwAbility)
              .skip(index)
              .findFirst()
              .orElseThrow()
              .copy();
      sa.setActivatingPlayer(p);
      if (!((PlayerControllerAi) p.getController())
          .playWithRollback(
              sa,
              a -> {
                if (mode.equals("counter") || mode.equals("flight")) a.getTargets().add(bear);
              })) throw new AssertionError(mode);
      t.finishSpyAction(g);
      trace("ajani-" + mode, "activated", g, p, q);
      t.finishStack(g);
      trace("ajani-" + mode, "resolved", g, p, q);
      if (mode.equals("avatar")) {
        p.setLife(3, null);
        t.finishSpyAction(g);
        trace("ajani-" + mode, "life-change", g, p, q);
      }
    }
  }

  static void mentor(CastingTrace t) {
    for (String mode : List.of("divide", "partial", "three", "draw", "choose", "miss", "life")) {
      Game g = t.initAndCreateGame();
      Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
      p.setTeam(1);
      q.setTeam(0);
      p.setLife(20, null);
      q.setLife(20, null);
      g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
      Card host = t.addCard("Ajani, Mentor of Heroes", p);
      host.addCounterInternal(CounterType.getType("LOYALTY"), 8, p, false, null, null);
      Card a = t.addCard("Ornithopter", p),
          b = t.addCard("Runeclaw Bear", p),
          c = t.addCard("Grizzly Bears", p);
      boolean dig = mode.equals("draw") || mode.equals("choose") || mode.equals("miss");
      if (dig) {
        for (String n :
            List.of(
                mode.equals("choose") ? "Ornithopter" : "Forest",
                mode.equals("miss") ? "Forest" : "Serra Angel",
                "Forest",
                "Forest",
                "Swamp")) t.addCardToZone(n, p, ZoneType.Library);
      }
      t.finishSpyAction(g);
      var sa =
          host.getSpellAbilities().stream()
              .filter(SpellAbility::isPwAbility)
              .skip(dig ? 1 : mode.equals("life") ? 2 : 0)
              .findFirst()
              .orElseThrow()
              .copy();
      sa.setActivatingPlayer(p);
      if (!((PlayerControllerAi) p.getController())
          .playWithRollback(
              sa,
              ability -> {
                if (dig || mode.equals("life")) return;
                ability.getTargets().add(a);
                ability.addDividedAllocation(a, mode.equals("three") ? 1 : 2);
                ability.getTargets().add(b);
                ability.addDividedAllocation(b, 1);
                if (mode.equals("three")) {
                  ability.getTargets().add(c);
                  ability.addDividedAllocation(c, 1);
                }
              })) throw new AssertionError(mode);
      t.finishSpyAction(g);
      trace("mentor-" + mode, "activated", g, p, q);
      if (mode.equals("partial")) {
        g.getAction().moveToHand(a, null);
        t.finishSpyAction(g);
      }
      t.finishStack(g);
      trace("mentor-" + mode, "resolved", g, p, q);
      if (dig)
        System.out.println(
            "TRACE mentor-"
                + mode
                + "-cards|"
                + String.join(",", p.getCardsIn(ZoneType.Hand).stream().map(Card::getName).toList())
                + "|"
                + String.join(
                    ",", p.getCardsIn(ZoneType.Library).stream().map(Card::getName).toList()));
    }
  }

  static void drawAndLoseLife(CastingTrace t) {
    for (boolean self : List.of(true, false)) {
      Game g = t.initAndCreateGame();
      Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
      p.setTeam(1);
      q.setTeam(0);
      p.setLife(20, null);
      q.setLife(2, null);
      g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
      t.addCards("Swamp", 2, p);
      for (int i = 0; i < 4; i++) {
        t.addCardToZone("Island", p, ZoneType.Library);
        t.addCardToZone("Island", q, ZoneType.Library);
      }
      t.finishSpyAction(g);
      if (!t.cast(
          t.addCardToZone("Sign in Blood", p, ZoneType.Hand),
          p,
          a -> a.getTargets().add(self ? p : q))) throw new AssertionError("Sign in Blood");
      t.finishStack(g);
      System.out.println(
          "TRACE sign-in-blood-"
              + (self ? "self" : "opponent")
              + "|"
              + p.getLife()
              + "|"
              + q.getLife()
              + "|"
              + p.getCardsIn(ZoneType.Hand).size()
              + "|"
              + q.getCardsIn(ZoneType.Hand).size()
              + "|"
              + p.getCardsIn(ZoneType.Library).size()
              + "|"
              + q.getCardsIn(ZoneType.Library).size());
    }
  }

  static void run(CastingTrace t) {
    ajani(t);
    mentor(t);
    drawAndLoseLife(t);
    for (String mode :
        List.of(
            "oran",
            "idle",
            "doubled",
            "prohibited",
            "entry",
            "stifle",
            "damage",
            "pump",
            "curse",
            "myr",
            "assassin",
            "vanished",
            "elder",
            "decoy",
            "thunder-tap",
            "thunder-flight",
            "late-flight",
            "blood-host",
            "blood-host-gone")) {
      Game g = t.initAndCreateGame();
      Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
      p.setTeam(1);
      q.setTeam(0);
      g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
      String name =
          switch (mode) {
            case "damage" -> "Ashen Firebeast";
            case "pump" -> "Akroan Phalanx";
            case "curse" -> "Carnifex Demon";
            case "myr" -> "Myr Galvanizer";
            case "assassin", "vanished" -> "Royal Assassin";
            case "elder" -> "Argothian Elder";
            case "decoy" -> "Master Decoy";
            case "thunder-tap", "thunder-flight", "late-flight" -> "Thundercloud Elemental";
            case "blood-host", "blood-host-gone" -> "Blood Host";
            default -> "Oran-Rief, the Vastwood";
          };
      Card host = t.addCard(name, p);
      host.setSickness(false);
      if (mode.equals("curse"))
        host.addCounterInternal(CounterType.getType("M1M1"), 2, p, false, null, null);
      if (!mode.equals("idle")) t.addCard("Grizzly Bears", p);
      p.setLife(20, null);
      q.setLife(20, null);
      Card target = t.addCard("Grizzly Bears", q);
      target.setTapped(mode.equals("assassin") || mode.equals("vanished"));
      t.addCard("Wind Drake", q);
      if (mode.equals("doubled")) t.addCard("Doubling Season", p);
      if (mode.equals("prohibited")) t.addCard("Solemnity", q);
      if (mode.equals("myr")) t.addCard("Myr Galvanizer", p).setTapped(true);
      String land =
          switch (mode) {
            case "damage", "pump" -> "Mountain";
            case "curse", "blood-host", "blood-host-gone" -> "Swamp";
            case "thunder-tap", "thunder-flight", "late-flight" -> "Island";
            case "decoy" -> "Plains";
            default -> "Forest";
          };
      var lands =
          t.addCards(
              land,
              mode.equals("late-flight") ? 5 : name.equals("Thundercloud Elemental") ? 4 : 3,
              p);
      if (mode.equals("elder")) lands.forEach(c -> c.setTapped(true));
      t.addCard("Island", q);
      t.finishSpyAction(g);
      if (host.isCreature())
        System.out.println(
            "TRACE activation-"
                + mode
                + "-creature-value|"
                + ComputerUtilCard.evaluateCreature(host));
      var ability =
          host.getSpellAbilities().stream()
              .filter(a -> a.isActivatedAbility() && !a.isManaAbility())
              .skip(mode.equals("thunder-flight") || mode.equals("late-flight") ? 1 : 0)
              .findFirst()
              .orElseThrow()
              .copy();
      ability.setActivatingPlayer(p);
      System.out.println(
          "TRACE activation-"
              + mode
              + "-guard|"
              + String.valueOf(ActivationGuard.problem(p, ability)));
      if (!((PlayerControllerAi) p.getController())
          .playWithRollback(
              ability,
              sa -> {
                switch (mode) {
                  case "assassin", "vanished", "decoy" -> sa.getTargets().add(target);
                  case "elder" -> {
                    sa.getTargets().add(lands.get(0));
                    sa.getTargets().add(lands.get(1));
                  }
                }
              })) throw new AssertionError(mode);
      t.finishSpyAction(g);
      trace(mode, "activated", g, p, q);
      if (mode.equals("entry")) t.addCard("Runeclaw Bear", q);
      if (mode.equals("stifle") || mode.equals("vanished") || mode.equals("blood-host-gone")) {
        var top = g.getStack().iterator().next().getSpellAbility();
        var response =
            t.addCardToZone(mode.equals("stifle") ? "Stifle" : "Unsummon", q, ZoneType.Hand);
        if (!t.cast(
            response,
            q,
            sa -> {
              if (mode.equals("stifle")) sa.getTargets().add(top);
              else sa.getTargets().add(mode.equals("blood-host-gone") ? host : target);
            })) throw new AssertionError(mode);
        g.getStack().resolveStack();
        t.finishSpyAction(g);
      }
      t.finishStack(g);
      trace(mode, "resolved", g, p, q);
      if (name.equals("Blood Host"))
        System.out.println("TRACE activation-" + mode + "-life|" + p.getLife());
      if (mode.equals("late-flight")) {
        if (!t.cast(
            t.addCardToZone("Flight", p, ZoneType.Hand), p, sa -> sa.getTargets().add(target)))
          throw new AssertionError(mode);
        t.finishStack(g);
        trace(mode, "granted", g, p, q);
      }
    }
  }
}
