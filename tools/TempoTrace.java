package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.ArrayList;
import java.util.List;

final class TempoTrace {
  private static void state(String mode, String step, Game g, Player p, Player q) {
    var fields = new ArrayList<String>();
    for (Player s : List.of(p, q)) {
      for (ZoneType z : List.of(ZoneType.Hand, ZoneType.Graveyard, ZoneType.Library)) {
        var names = s.getCardsIn(z).stream().map(Card::getName);
        fields.add(String.join(",", (z == ZoneType.Library ? names : names.sorted()).toList()));
      }
      fields.add(
          String.join(
              ",",
              s.getCreaturesInPlay().stream()
                  .map(
                      c ->
                          c.getName()
                              + "/"
                              + c.getNetPower()
                              + "/"
                              + c.getNetToughness()
                              + "/"
                              + c.getCounters(CounterEnumType.P1P1))
                  .sorted()
                  .toList()));
    }
    System.out.println(
        "TRACE tempo-"
            + mode
            + "-"
            + step
            + "|"
            + g.getStack().size()
            + "|"
            + String.join("|", fields));
  }

  static void run(CastingTrace t) {
    for (String mode :
        List.of(
            "cut-own",
            "cut-foe",
            "cut-stifle",
            "terror",
            "disfigure",
            "digger",
            "digger-empty",
            "digger-remove",
            "clique",
            "clique-land",
            "clique-remove",
            "clique-stifle")) {
      Game g = t.initAndCreateGame();
      Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
      p.setTeam(1);
      q.setTeam(0);
      p.setLife(20, null);
      q.setLife(20, null);
      for (int i = 0; i < 4; i++) {
        t.addCardToZone("Plains", p, ZoneType.Library);
        t.addCardToZone("Forest", q, ZoneType.Library);
      }
      t.addCards("Island", 4, p);
      t.addCards("Swamp", 4, p);
      t.addCard("Island", q);
      t.addCard("Swamp", q);
      var active = mode.startsWith("cut-") && !mode.equals("cut-own") ? q : p;
      g.getPhaseHandler().devModeSet(PhaseType.MAIN1, active, false);
      Card target = null;
      String name;
      if (mode.startsWith("cut")) {
        t.addCard("Brineborn Cutthroat", p);
        name = "Opt";
      } else if (mode.startsWith("digger")) {
        name = "Gravedigger";
        if (!mode.endsWith("empty"))
          target = t.addCardToZone("Runeclaw Bear", p, ZoneType.Graveyard);
      } else if (mode.startsWith("clique")) {
        name = "Vendilion Clique";
        t.addCardToZone("Swamp", q, ZoneType.Hand);
        if (!mode.endsWith("land"))
          target =
              t.addCardToZone(
                  mode.equals("clique-remove") ? "Elvish Spirit Guide" : "Serra Angel",
                  q,
                  ZoneType.Hand);
      } else {
        name = mode.equals("terror") ? "Terror" : "Disfigure";
        target = t.addCard(mode.equals("terror") ? "Hill Giant" : "Darksteel Myr", q);
      }
      t.finishSpyAction(g);
      Card victim = target;
      if (!t.cast(
          t.addCardToZone(name, p, ZoneType.Hand),
          p,
          mode.equals("terror") || mode.equals("disfigure")
              ? sa -> sa.getTargets().add(victim)
              : null)) throw new AssertionError(mode);
      t.finishSpyAction(g);
      state(mode, "cast", g, p, q);
      if (!mode.startsWith("cut")) {
        g.getStack().resolveStack();
        t.finishSpyAction(g);
        state(mode, "first", g, p, q);
      }
      if (mode.endsWith("stifle")) {
        var trigger = g.getStack().peekAbility();
        if (!t.cast(
            t.addCardToZone("Stifle", q, ZoneType.Hand), q, sa -> sa.getTargets().add(trigger)))
          throw new AssertionError(mode);
      } else if (mode.equals("digger-remove")) {
        if (!t.cast(
            t.addCardToZone("Cremate", q, ZoneType.Hand), q, sa -> sa.getTargets().add(victim)))
          throw new AssertionError(mode);
      } else if (mode.equals("clique-remove")) {
        var mana = victim.getManaAbilities().get(0);
        mana.setActivatingPlayer(q);
        if (!((PlayerControllerAi) q.getController()).playWithRollback(mana, null))
          throw new AssertionError(mode);
      }
      t.finishStack(g);
      state(mode, "resolved", g, p, q);
    }
  }
}
