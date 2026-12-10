M: MODULE
  SIGNAL done;
  DCL buffer BUFFER(1) INT;
  DCL line CHARS;
  DCL n INT;
  DCL sum LONG_INT INIT := 0;
  DCL output TEXT(64);

  Producer: PROCESS ();
    DCL i INT;
    DO FOR i := 1 TO n;
      SEND buffer(i);
    OD;
    SEND buffer(-1);
  END Producer;

  Consumer: PROCESS ();
    DCL value INT;
    DO FOR EVER;
      RECEIVE CASE
        (buffer IN value):
          IF value < 0 THEN
            EXIT;
          FI;
          sum := sum + LONG_INT(value);
      ESAC;
    OD;
    SEND done;
  END Consumer;

  line := READLINE();
  READTEXT(line, "%C", n);

  START Producer();
  START Consumer();

  RECEIVE CASE
    (done):
  ESAC;

  WRITETEXT(output, "%C", sum);
  WRITELINE(output);
END M;
