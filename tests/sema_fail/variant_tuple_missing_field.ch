M: MODULE
  NEWMODE V = STRUCT(
    tag INT,
    CASE tag OF
      (1): a INT,
      (2): b LONG_INT, c INT,
      ELSE d CHAR
    ESAC
  );
  DCL v V;
  v := [.tag: 2, .b: 5];
END M;
