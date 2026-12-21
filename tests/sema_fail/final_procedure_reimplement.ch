M: MODULE
  NEWMODE Base = MODULE SPEC
    GRANT Inc;
    Inc: PROC () FINAL END Inc;
  END Base;
  NEWMODE Base = MODULE BODY
    Inc: PROC () FINAL;
    END Inc;
  END Base;
  NEWMODE Derived = MODULE SPEC BASED_ON Base
    GRANT Inc;
    Inc: PROC () REIMPLEMENT END Inc;
  END Derived;
  NEWMODE Derived = MODULE BODY BASED_ON Base
    Inc: PROC () REIMPLEMENT;
    END Inc;
  END Derived;
END M;
