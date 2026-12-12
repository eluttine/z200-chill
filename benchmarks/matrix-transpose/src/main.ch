M: MODULE
  SYN max_size = 512;

  DCL matrix ARRAY (1:max_size, 1:max_size) LONG_INT;
  DCL transposed ARRAY (1:max_size, 1:max_size) LONG_INT;
  DCL line CHARS;
  DCL n INT;
  DCL i INT;
  DCL j INT;
  DCL sum LONG_INT INIT := 0;
  DCL output TEXT(64);

  line := READLINE();
  READTEXT(line, "%C", n);

  DO FOR i := 1 TO n;
    DO FOR j := 1 TO n;
      matrix(i, j) := LONG_INT(i) * LONG_INT(max_size) + LONG_INT(j);
    OD;
  OD;

  DO FOR i := 1 TO n;
    DO FOR j := 1 TO n;
      transposed(j, i) := matrix(i, j);
    OD;
  OD;

  DO FOR i := 1 TO n;
    DO FOR j := 1 TO n;
      sum := sum + transposed(i, j);
    OD;
  OD;

  WRITETEXT(output, "%C", sum);
  WRITELINE(output);
END M;
