# What an application or a site says of the images it lets resize.
lib: {
  enable = lib.mkEnableOption "its images resized and converted on request, under /_nidril/image";
  port = lib.mkOption { type = lib.types.nullOr lib.types.port; default = null; description = "Loopback port of imgproxy, which does the work."; };
  widths = lib.mkOption { type = lib.types.listOf (lib.types.ints.between 16 3840); default = [ 128 256 384 640 828 1080 1200 1920 3840 ]; description = "The only widths made, in pixels."; };
  qualities = lib.mkOption { type = lib.types.listOf (lib.types.ints.between 1 100); default = [ 75 ]; description = "The only qualities made. The first is used when none is asked."; };
  origins = lib.mkOption { type = lib.types.listOf (lib.types.strMatching "[a-z0-9.-]+"); default = [ ]; description = "Other hosts whose images are accepted, over HTTPS."; };
  hours = lib.mkOption { type = lib.types.ints.positive; default = 24; description = "How long a made image is kept and served as it is."; };
}
