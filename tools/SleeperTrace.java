package forge.ai;

import forge.game.Game;
import forge.game.GameEntity;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.DelayedReveal;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import forge.util.collect.FCollectionView;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;

final class SleeperTrace {
  private static final String WALKER = "Ajani, Sleeper Agent";

  private static void trace(String mode, String step, Game g, Player p, Player q) {
    var values = new ArrayList<String>();
    values.add(Integer.toString(g.getStack().size()));
    for (Player s : List.of(p, q)) {
      values.add(s.getLife() + "/" + s.getPoisonCounters());
      values.add(ActivationTrace.board(s));
      for (ZoneType z :
          List.of(ZoneType.Hand, ZoneType.Library, ZoneType.Graveyard, ZoneType.Command)) {
        var names = new ArrayList<String>();
        for (Card c : s.getCardsIn(z)) names.add(c.getName());
        if (z != ZoneType.Library) names.sort(String::compareTo);
        values.add(String.join(",", names));
      }
    }
    System.out.println("TRACE sleeper-" + mode + "-" + step + "|" + String.join("|", values));
  }

  static void run(CastingTrace t) {
    for (String mode :
        List.of(
            "cast-green",
            "cast-white",
            "cast-life",
            "cast-doubled",
            "put-direct",
            "reveal-creature",
            "reveal-walker",
            "keep",
            "bottom",
            "auto-land",
            "auto-instant",
            "divide",
            "part",
            "none",
            "emblem-creature",
            "emblem-stifle",
            "emblem-opponent",
            "emblem-artifact",
            "emblem-walker")) {
      Game g = t.initAndCreateGame();
      Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
      p.setTeam(1);
      q.setTeam(0);
      p.setLife(20, null);
      q.setLife(20, null);
      g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
      if (mode.startsWith("cast") || mode.equals("put-direct")) {
        if (!mode.equals("put-direct")) {
          for (String n : List.of("Wastes", "Forest", "Plains")) t.addCard(n, p);
          if (mode.equals("cast-green")) t.addCard("Forest", p);
          if (mode.equals("cast-white")) t.addCard("Plains", p);
          if (mode.equals("cast-doubled")) t.addCard("Doubling Season", p);
        }
        Card h = t.addCardToZone(WALKER, p, ZoneType.Hand);
        t.finishSpyAction(g);
        if (mode.equals("put-direct"))
          g.getAction().moveToPlay(h, null, forge.game.ability.AbilityKey.newMap());
        else {
          if (!t.cast(h, p, null)) throw new AssertionError(mode);
          t.finishSpyAction(g);
          trace(mode, "announced", g, p, q);
        }
        t.finishStack(g);
        t.finishSpyAction(g);
        trace(mode, "entered", g, p, q);
        continue;
      }
      boolean emblem = mode.startsWith("emblem");
      boolean divide = List.of("divide", "part", "none").contains(mode);
      Card host = t.addCard(WALKER, p);
      host.addCounterInternal(CounterEnumType.LOYALTY, emblem ? 6 : 4, p, false, null, null);
      Card a = null, b = null;
      if (divide && !mode.equals("none")) {
        a = t.addCard("Grizzly Bears", p);
        b = t.addCard("Runeclaw Bear", q);
      }
      if (!divide && !emblem) {
        String top =
            switch (mode) {
              case "reveal-creature" -> "Grizzly Bears";
              case "reveal-walker" -> "Ajani Goldmane";
              case "auto-instant" -> "Lightning Bolt";
              default -> "Mountain";
            };
        t.addCardToZone(top, p, ZoneType.Library);
        t.addCardToZone("Island", p, ZoneType.Library);
      }
      if (mode.equals("emblem-stifle")) t.addCard("Island", q);
      if (mode.equals("emblem-walker")) t.addCards("Plains", 4, p);
      t.finishSpyAction(g);
      var sa =
          host.getSpellAbilities().stream()
              .filter(SpellAbility::isPwAbility)
              .skip(emblem ? 2 : divide ? 1 : 0)
              .findFirst()
              .orElseThrow()
              .copy();
      sa.setActivatingPlayer(p);
      Card first = a, second = b;
      if (!((PlayerControllerAi) p.getController())
          .playWithRollback(
              sa,
              ability -> {
                if (first != null) {
                  ability.getTargets().add(first);
                  ability.addDividedAllocation(first, 1);
                  ability.getTargets().add(second);
                  ability.addDividedAllocation(second, 2);
                }
              })) throw new AssertionError(mode);
      t.finishSpyAction(g);
      trace(mode, "activated", g, p, q);
      if (mode.equals("part")) {
        g.getAction().moveToHand(a, null);
        t.finishSpyAction(g);
      }
      if (mode.equals("bottom") || mode.equals("keep")) {
        p.runWithController(
            () -> t.finishStack(g),
            new PlayerControllerAi(g, p, p.getLobbyPlayer()) {
              @Override
              public <T extends GameEntity> List<T> chooseEntitiesForEffect(
                  FCollectionView<T> options,
                  int min,
                  int max,
                  DelayedReveal reveal,
                  SpellAbility ability,
                  String title,
                  Player related,
                  Map<String, Object> params) {
                if (min != 0 || max != 1) throw new AssertionError(mode);
                return mode.equals("bottom") ? List.of(options.get(0)) : List.of();
              }
            });
      } else t.finishStack(g);
      trace(mode, "resolved", g, p, q);
      if (emblem) {
        Player caster = mode.equals("emblem-opponent") ? q : p;
        if (caster == q) g.getPhaseHandler().devModeSet(PhaseType.MAIN2, q);
        String spell =
            mode.equals("emblem-artifact")
                ? "Spellbook"
                : mode.equals("emblem-walker") ? "Ajani Goldmane" : "Ornithopter";
        if (!t.cast(t.addCardToZone(spell, caster, ZoneType.Hand), caster, null))
          throw new AssertionError(mode);
        t.finishSpyAction(g);
        trace(mode, "spell", g, p, q);
        if (mode.equals("emblem-stifle")) DarettiTrace.stifle(t, g, q);
        g.getStack().resolveStack();
        t.finishSpyAction(g);
        trace(mode, "first-resolved", g, p, q);
        t.finishStack(g);
        trace(mode, "done", g, p, q);
      }
    }
  }
}
