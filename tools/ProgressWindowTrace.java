import java.awt.Window;
import javax.swing.JOptionPane;
import javax.swing.JProgressBar;
import javax.swing.SwingUtilities;
import javax.swing.WindowConstants;

import forge.GuiDesktop;
import forge.Singletons;
import forge.gui.GuiBase;
import forge.gui.GuiProgressBarWindow;
import forge.toolbox.FSkin;

/** Exercise the real Java dialog because the original TestNG method has a commented-out body. */
public final class ProgressWindowTrace {
    private static void trace(GuiProgressBarWindow window, String phase) {
        JProgressBar bar = window.getProgressBar();
        System.out.printf("TRACE progress-window|%s|%s|%s|%d|%d|%d|%s|%d%n",
                phase, window.getTitle(), window.isVisible(), bar.getMinimum(), bar.getMaximum(),
                bar.getValue(), bar.isStringPainted() ? bar.getString() : "",
                Math.round(bar.getPercentComplete() * 100));
    }

    private static void run() {
        GuiProgressBarWindow window = new GuiProgressBarWindow();
        window.setModal(false);
        window.setDefaultCloseOperation(WindowConstants.DISPOSE_ON_CLOSE);
        try {
            trace(window, "created");
            window.setVisible(true);
            trace(window, "opened");
            window.setVisible(true);
            window.setProgressRange(10, 160);
            trace(window, "range");
            window.increment();
            trace(window, "increment");
            window.getProgressBar().setString("Validating");
            window.getProgressBar().setStringPainted(true);
            trace(window, "text");
            window.reset();
            trace(window, "positive-minimum-reset");
            window.getProgressBar().setValue(500);
            trace(window, "maximum");
            window.increment();
            trace(window, "increment-at-maximum");
            window.setProgressRange(20, 18);
            trace(window, "inverted-range");
            window.setProgressRange(-5, 5);
            window.reset();
            trace(window, "reset");
            window.dispose();
            trace(window, "closed");
            window.setVisible(true);
            trace(window, "reopened");
        } finally {
            window.dispose();
        }
    }

    public static void main(String[] args) {
        try {
            GuiBase.setInterface(new GuiDesktop());
            Singletons.initializeOnce(true);
            FSkin.loadFull(true);
            SwingUtilities.invokeAndWait(() -> {
                try {
                    var owner = JOptionPane.getRootFrame();
                    owner.setSize(480, 320);
                    owner.setVisible(true);
                    run();
                } finally {
                    for (Window window : Window.getWindows()) window.dispose();
                }
            });
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
        System.exit(0);
    }
}
