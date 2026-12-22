import java.awt.*; import java.awt.event.*; import java.awt.image.BufferedImage; import java.nio.file.*;
/** A tray icon as Java programs such as JDownloader make it, for xtray.py. */
public class XTray {
    static void log(String s) { try { Files.writeString(Path.of("xtray.log"), s + "\n", StandardOpenOption.CREATE, StandardOpenOption.APPEND); } catch (Exception e) { } }
    public static void main(String[] a) throws Exception {
        log("supported " + SystemTray.isSupported());
        BufferedImage i = new BufferedImage(24, 24, BufferedImage.TYPE_INT_ARGB);
        Graphics g = i.getGraphics(); g.setColor(new Color(220, 30, 40)); g.fillRect(0, 0, 24, 24); g.dispose();
        PopupMenu m = new PopupMenu(); MenuItem q = new MenuItem("Beenden"); q.addActionListener(e -> { log("menu"); System.exit(0); }); m.add(q);
        TrayIcon t = new TrayIcon(i, "Java-Test", m); t.setImageAutoSize(true);
        t.addMouseListener(new MouseAdapter() { public void mouseClicked(MouseEvent e) { Point p = MouseInfo.getPointerInfo().getLocation(); log("click " + e.getButton() + " " + e.getXOnScreen() + " " + e.getYOnScreen() + " mouse " + p.x + " " + p.y); } });
        SystemTray.getSystemTray().add(t); log("added");
    }
}
